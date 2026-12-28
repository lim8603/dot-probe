import type { APIRequestContext, Page, Route } from '@playwright/test';
import { expect, test } from './fixtures';
import { apiToken, DEVELOPER_PASS, DEVELOPER_USER, loginAs, rowByName } from './helpers';
import { createRelease, createSeries, developerToken, dropSeries, serverUsesFixtureKey, signHex } from './software';

/**
 * Software release registration live-server e2e.
 *
 * Software has three levels, so registering takes two steps: create a series
 * (`/sw-packages`, JSON), then upload an OS build under it (`/sw-releases`, multipart). The
 * dialog on screen is likewise a series pick plus an OS pick, not a name field. The screen
 * has three tabs (packages, releases, instances); registration is Add on the releases tab,
 * while Add on the first tab registers a series.
 *
 * Runs as Developer. Registering and removing series and releases is Developer-only
 * (`require_package_register` on the server, ADR-046): an Administrator gets 403 from the
 * API and a disabled Add on screen. So this file does not inherit the admin session and
 * signs in as the bootstrap `developer` account, for both UI and API. On a DB without that
 * account (first started before it was seeded) the whole file is skipped.
 *
 * Assumptions and helpers: ./helpers.ts. The success path also needs the server started
 * with the e2e fixture OTA public key (see the playwright.config.ts header):
 *
 *   OTA_PUBLIC_KEY=032fcd2723f63c50d7d2838bdfb7030369b4832952e802d6b3e9c02d7e49a5d4
 *
 * The paired test-only fixture private key (not a secret, unrelated to production keys) and
 * the series and release seeds live in `./software.ts`. With another server key the
 * success-path test skips itself, and the failure path (bad signature → 422 banner) always
 * runs regardless of the key.
 */

/** Opens the releases tab of the software screen and waits until the tab is selected. */
async function openReleasesTab(page: Page): Promise<void> {
  await page.goto('/master/sw-packages');
  await page.getByRole('tab', { name: '릴리즈', exact: true }).click();
  await expect(page.getByRole('tab', { name: '릴리즈', exact: true })).toHaveAttribute('aria-selected', 'true');
}

// Inheriting the admin storageState would show a disabled Add, so sign in as Developer from an empty session.
test.use({ storageState: { cookies: [], origins: [] } });

test.beforeEach(async ({ page, request }) => {
  test.skip(
    (await developerToken(request)) === null,
    'DB without the bootstrap developer account; see the file header',
  );
  await loginAs(page, DEVELOPER_USER, DEVELOPER_PASS);
});

test('software release registration: signature verified, listed, deleted', async ({ page, request, cleanup }) => {
  test.skip(
    !(await serverUsesFixtureKey(request)),
    'server not started with the e2e fixture OTA_PUBLIC_KEY; see the file header',
  );
  const name = 'e2e-pkg';
  // Fixed name, so first remove a row a crashed previous run left behind.
  cleanup.track('sw-packages', name);
  await cleanup.reclaim();
  await createSeries(request, name);
  const fileBytes = Buffer.from(`e2e package payload ${name}`);

  await openReleasesTab(page);

  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('릴리즈 추가')).toBeVisible();
  // The series is picked from the registered ones, not a new name.
  await dialog.getByRole('combobox', { name: /^패키지/ }).click();
  await page.getByRole('option', { name, exact: true }).click();
  await dialog.getByLabel('버전').fill('1.0.0');
  await dialog
    .locator('input[type="file"]')
    .setInputFiles({ name: `${name}.bin`, mimeType: 'application/octet-stream', buffer: fileBytes });
  await expect(dialog.getByText(`${name}.bin`)).toBeVisible();
  await dialog.getByLabel('서명').fill(signHex(fileBytes));
  await dialog.getByRole('button', { name: '추가', exact: true }).click();

  // Success banner: verified chip and a button that copies the hash (the hash itself is not shown).
  await expect(dialog.getByText('릴리즈가 추가되었습니다')).toBeVisible();
  await expect(dialog.getByText('서명 검증됨')).toBeVisible();
  await expect(dialog.getByRole('button', { name: '해시 복사' })).toBeVisible();
  await dialog.getByRole('button', { name: '닫기', exact: true }).first().click();

  // It shows in the list; selecting the row shows the detail header (series + version) with
  // immutable and signature chips, and the artifact table (verified on each row).
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();
  await rowByName(page, name).click();
  await expect(page.getByRole('heading', { name: `${name} 1.0.0`, exact: true })).toBeVisible();
  await expect(page.getByText('불변 이력', { exact: true })).toBeVisible();
  await expect(page.getByText('서명 모두 검증됨', { exact: true })).toBeVisible();
  // Release notes are designed but not in the contract yet (rule 30).
  await expect(page.locator('[data-attr-pending]')).toHaveText('계약 준비 중');
  const artifactTable = page.getByRole('table', { name: '아티팩트' });
  await expect(artifactTable.getByRole('row').nth(1).getByText('검증됨', { exact: true })).toBeVisible();

  // Cleanup: delete the release. The `cleanup` fixture removes the series.
  await rowByName(page, name).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('삭제되었습니다.')).toBeVisible();
  await expect(rowByName(page, name)).toHaveCount(0);
});

test('software release registration: a failed signature check is not registered and shows a banner', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-badsig';
  cleanup.track('sw-packages', name);
  await cleanup.reclaim();
  await createSeries(request, name);

  await openReleasesTab(page);
  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('combobox', { name: /^패키지/ }).click();
  await page.getByRole('option', { name, exact: true }).click();
  await dialog.getByLabel('버전').fill('1.0.0');
  await dialog.locator('input[type="file"]').setInputFiles({
    name: 'bad.bin',
    mimeType: 'application/octet-stream',
    buffer: Buffer.from('tampered payload'),
  });
  // A well-formed signature (128 hex chars) that does not match the content → server 422 (BR-SOL-04).
  await dialog.getByLabel('서명').fill('ab'.repeat(64));
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog.getByText(/서명 검증에 실패했습니다/)).toBeVisible();
  // The input stays, so it can be fixed and retried.
  await expect(dialog.getByLabel('버전')).toHaveValue('1.0.0');
  await dialog.getByRole('button', { name: '취소' }).click();
});

test('software instance: changing the organization uses the card edit mode and the cancel-save bar', async ({
  page,
  request,
}) => {
  test.skip(
    !(await serverUsesFixtureKey(request)),
    'server not started with the e2e fixture OTA_PUBLIC_KEY; see the file header',
  );
  const token = await developerToken(request);
  const auth = { headers: { Authorization: `Bearer ${token!}` } };
  const host = 'e2e-edit-host';
  const seriesId = await createSeries(request, 'e2e-edit-pkg');
  let instanceId: string | null = null;
  try {
    const releaseId = await createRelease(request, seriesId, '1.0.0');
    const release = (await (await request.get(`/api/v1/sw-releases/${releaseId}`, auth)).json()) as {
      artifacts: { id: string }[];
    };
    const created = await request.post('/api/v1/sw-instances', {
      ...auth,
      data: { artifact_id: release.artifacts[0].id, host_name: host, organization_id: null },
    });
    expect(created.status(), await created.text()).toBe(201);
    instanceId = ((await created.json()) as { id: string }).id;

    await page.goto('/master/sw-packages');
    await page.getByRole('tab', { name: '설치본', exact: true }).click();
    await page.getByPlaceholder('호스트 · 개체 이름 · 주소로 찾기').fill(host);
    await page.getByRole('row').filter({ hasText: host }).click();
    // The agent version is designed but not in the contract yet (rule 30).
    await expect(page.locator('[data-attr-pending]')).toHaveText('계약 준비 중');
    await page.getByTestId('detail-edit').click();

    // Same edit idiom as every other master-data card: the "Editing" chip, no header edit
    // button while editing, and the save bar with cancel before save.
    await expect(page.getByTestId('detail-editing')).toBeVisible();
    await expect(page.getByTestId('detail-edit')).toHaveCount(0);
    const bar = page.getByTestId('edit-toggle-bar');
    await expect(bar.getByRole('button')).toHaveText(['취소', '저장']);
    await bar.getByRole('button', { name: '취소' }).click();
    await expect(page.getByTestId('detail-editing')).toHaveCount(0);
  } finally {
    if (instanceId) await request.delete(`/api/v1/test-support/sw-instances/${instanceId}`, auth);
    await dropSeries(request, seriesId);
  }
});

test('software instance: installing a fleet of a pair says it starts again, and one refused for the other fleet leads to its stop', async ({
  page,
  request,
}) => {
  test.skip(
    !(await serverUsesFixtureKey(request)),
    'server not started with the e2e fixture OTA_PUBLIC_KEY; see the file header',
  );
  const token = await developerToken(request);
  const auth = { headers: { Authorization: `Bearer ${token!}` } };
  const [host, other] = ['e2e-pair-host-a', 'e2e-pair-host-b'];
  const seriesId = await createSeries(request, 'e2e-pair-pkg');
  const made: string[] = [];
  try {
    const releaseId = await createRelease(request, seriesId, '1.0.0');
    const release = (await (await request.get(`/api/v1/sw-releases/${releaseId}`, auth)).json()) as {
      artifacts: { id: string }[];
    };
    for (const name of [host, other]) {
      const created = await request.post('/api/v1/sw-instances', {
        ...auth,
        data: { artifact_id: release.artifacts[0].id, host_name: name, organization_id: null, state: 'Running' },
      });
      expect(created.status(), await created.text()).toBe(201);
      made.push(((await created.json()) as { id: string }).id);
    }
    const [main, backup] = made;
    // The pair and what the hosts answer are held here: no agent runs on either.
    const json = (body: unknown, status = 200) => ({ status, contentType: 'application/json', body: JSON.stringify(body) });
    await page.route('**/api/v1/fleet-pairs', (route) =>
      route.fulfill(
        json([{ main_install_id: main, backup_install_id: backup, main_awaits_install: true, backup_awaits_install: false }]),
      ),
    );
    let refused = true;
    const installs: string[] = [];
    await page.route('**/api/v1/sw-instances/*/install', (route) => {
      installs.push(new URL(route.request().url()).pathname.split('/').at(-2)!);
      const reason_params = { host, other, other_install: backup };
      return route.fulfill(
        refused
          ? json({ error: 'the other fleet runs', reason_code: 'fleet_pair.other_running', reason_params }, 409)
          : json({ id: main }),
      );
    });
    const controls: string[] = [];
    await page.route('**/api/v1/sw-instances/*/control', (route) => {
      const { verb } = route.request().postDataJSON() as { verb: string };
      controls.push(`${verb} ${new URL(route.request().url()).pathname.split('/').at(-2)!}`);
      return route.fulfill(json({ id: backup }));
    });

    await page.goto('/master/sw-packages');
    await page.getByRole('tab', { name: '설치본', exact: true }).click();
    await page.getByPlaceholder('호스트 · 개체 이름 · 주소로 찾기').fill(host);
    await page.getByRole('row').filter({ hasText: host }).click();
    await page.getByRole('button', { name: '업데이트', exact: true }).click();
    const says = page.locator('[data-install-restarts]');
    await expect(says).toContainText(`${host}의 관제를 다시 켭니다. 정지해 둔 관제도 켜집니다`);
    await expect(says).toContainText('저장한 이중화 설정이 함께 적용됩니다');
    await page.getByRole('combobox', { name: '버전' }).click();
    await page.getByRole('option', { name: '1.0.0' }).click();
    const go = page.getByRole('button', { name: '설치', exact: true });
    await go.click();

    // Refused, the form stays and the other fleet's stop is at hand; it asks first.
    const stopOther = page.locator('[data-stop-other-fleet]');
    await expect(page.getByRole('alert').filter({ has: stopOther })).toContainText('둘이 함께 로봇을 몹니다');
    if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/pair-install.png` });
    await stopOther.click();
    const question = page.getByRole('dialog');
    await expect(question).toContainText(`${other}의 관제 정지`);
    await expect(question).toContainText('로봇이 멈춥니다');
    if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/pair-stop.png` });
    expect(controls).toEqual([]);
    await question.getByRole('button', { name: '정지', exact: true }).click();
    await expect(question).toHaveCount(0);
    expect(controls).toEqual([`Stop ${backup}`]);
    await expect(page.getByText(`${other}의 관제를 정지했습니다`)).toBeVisible();

    refused = false;
    await go.click();
    await expect(page.getByText('설치가 끝났습니다.')).toBeVisible();
    await expect(says).toHaveCount(0);
    expect(installs).toEqual([main, main]);

    // Its own stop asks as well: the other fleet may not take over.
    await page.getByRole('button', { name: '정지', exact: true }).click();
    await expect(question).toContainText(`${host}의 관제 정지`);
    await question.getByRole('button', { name: '취소' }).click();
    expect(controls).toHaveLength(1);
  } finally {
    for (const id of made) await request.delete(`/api/v1/test-support/sw-instances/${id}`, auth);
    await dropSeries(request, seriesId);
  }
});

/** Two installs of one package on two hosts, standing for the fleets of a pair; no agent runs on either. */
async function twoFleets(request: APIRequestContext, name: string, state: string) {
  const token = await developerToken(request);
  const auth = { headers: { Authorization: `Bearer ${token!}` } };
  const hosts = [`e2e-${name}-a`, `e2e-${name}-b`];
  const seriesId = await createSeries(request, `e2e-${name}-pkg`);
  const installs: string[] = [];
  const drop = async () => {
    for (const id of installs) await request.delete(`/api/v1/test-support/sw-instances/${id}`, auth);
    await dropSeries(request, seriesId);
  };
  try {
    const releaseId = await createRelease(request, seriesId, '1.0.0');
    const release = (await (await request.get(`/api/v1/sw-releases/${releaseId}`, auth)).json()) as {
      artifacts: { id: string }[];
    };
    for (const host_name of hosts) {
      const created = await request.post('/api/v1/sw-instances', {
        ...auth,
        data: { artifact_id: release.artifacts[0].id, host_name, organization_id: null, state },
      });
      expect(created.status(), await created.text()).toBe(201);
      installs.push(((await created.json()) as { id: string }).id);
    }
  } catch (error) {
    await drop();
    throw error;
  }
  return { hosts, installs, seriesId, drop };
}

/** What the server answers for a fleet that may not start beside `other`. */
const besideRefusal = (running: boolean, host: string, other: string, install: string, more: Record<string, string>) => ({
  status: 409,
  json: {
    error: 'the other fleet',
    reason_code: running ? 'fleet_pair.other_running' : 'fleet_pair.other_unknown',
    reason_params: { host, other, other_install: install, former: 'false', confirmable: 'false', ...more },
  },
});

/** Opens the installs tab with the one install of `host` picked. */
async function openInstall(page: Page, host: string): Promise<void> {
  await page.goto('/master/sw-packages');
  await page.getByRole('tab', { name: '설치본', exact: true }).click();
  await page.getByPlaceholder('호스트 · 개체 이름 · 주소로 찾기').fill(host);
  await page.getByRole('row').filter({ hasText: host }).click();
}

test('software instance: a fleet starts beside one nobody can speak for only on the word of a person who saw it stopped', async ({
  page,
  request,
}) => {
  test.skip(!(await serverUsesFixtureKey(request)), 'server not started with the e2e fixture OTA_PUBLIC_KEY; see the file header');
  const { hosts, installs, drop } = await twoFleets(request, 'word-start', 'Stopped');
  const [host, other] = hosts;
  const [main, backup] = installs;
  try {
    const asked: unknown[] = [];
    let answer: object = besideRefusal(false, host, other, backup, {});
    await page.route(`**/api/v1/sw-instances/${main}/control`, (route) => {
      asked.push(route.request().postDataJSON());
      return route.fulfill(answer);
    });
    await openInstall(page, host);
    const start = page.getByRole('button', { name: '기동', exact: true });
    const stopOther = page.locator('[data-stop-other-fleet]');
    const seen = page.locator('[data-other-fleet-seen]');
    const notice = page.getByRole('alert').filter({ hasText: other });

    // Nobody answers for it and no word is taken: neither a stop nor a word is offered.
    await start.click();
    await expect(notice).toContainText(`${other}의 에이전트가 답하게 한 뒤 다시 하세요`);
    await expect(notice).not.toContainText('먼저 정지하세요');
    await expect(stopOther).toHaveCount(0);
    await expect(seen).toHaveCount(0);

    // Its agent only reports that it runs: no stop reaches it from here, so it is stopped at its host.
    answer = besideRefusal(true, host, other, backup, { by_report: 'true' });
    await start.click();
    await expect(notice).toContainText(`${other}에 가서 관제를 정지하세요`);
    await expect(stopOther).toHaveCount(0);
    await expect(seen).toHaveCount(0);
    if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/word-reported.png` });

    // A word is taken: it is asked for with what comes of a wrong one, and sent only once given.
    answer = besideRefusal(false, host, other, backup, { confirmable: 'true' });
    await start.click();
    await expect(seen).toBeVisible();
    await expect(stopOther).toHaveCount(0);
    if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/word-notice.png` });
    await seen.click();
    const question = page.getByRole('dialog');
    await expect(question).toContainText(`${other}의 관제가 아직 돌고 있으면 두 관제가 함께 로봇을 몹니다`);
    // Its host cannot bring it back beside this one, so autostart is no part of the question.
    await expect(question).not.toContainText('자동 시작');
    const go = question.getByRole('button', { name: '기동', exact: true });
    await expect(go).toBeDisabled();
    await question.getByRole('button', { name: '취소' }).click();
    expect(asked).toEqual([{ verb: 'Start' }, { verb: 'Start' }, { verb: 'Start' }]);
    await seen.click();
    await question.getByRole('checkbox').check();
    if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/word-start.png` });

    // The agent came back and says it runs: the word does not count, and its stop is offered.
    answer = besideRefusal(true, host, other, backup, {});
    await go.click();
    await expect(question).toHaveCount(0);
    await expect(stopOther).toBeVisible();
    await expect(seen).toHaveCount(0);
    expect(asked.at(-1)).toEqual({ verb: 'Start', confirmed_stopped: [backup] });

    // A press of its own begins without the word given before.
    answer = { json: { id: main } };
    await start.click();
    await expect(page.getByText('기동 요청이 받아들여졌습니다.')).toBeVisible();
    expect(asked.at(-1)).toEqual({ verb: 'Start' });
  } finally {
    await drop();
  }
});

test('software instance: a start that takes over says that orders may be missing, and one beside the last records has no way on', async ({
  page,
  request,
}) => {
  test.skip(!(await serverUsesFixtureKey(request)), 'server not started with the e2e fixture OTA_PUBLIC_KEY; see the file header');
  const { hosts, installs, drop } = await twoFleets(request, 'word-over', 'Stopped');
  const [host, other] = hosts;
  const [main, backup] = installs;
  const refusal = (reason_code: string, more: Record<string, string>) => ({
    status: 409,
    json: {
      error: 'the other fleet',
      reason_code,
      reason_params: { host, other, other_install: backup, former: 'false', confirmable: 'false', by_report: 'false', takes_over: 'false', ...more },
    },
  });
  try {
    const asked: unknown[] = [];
    let answer: object = refusal('fleet_pair.other_held_last', {});
    await page.route(`**/api/v1/sw-instances/${main}/control`, (route) => {
      asked.push(route.request().postDataJSON());
      return route.fulfill(answer);
    });
    await openInstall(page, host);
    const start = page.getByRole('button', { name: '기동', exact: true });
    const seen = page.locator('[data-other-fleet-seen]');
    const notice = page.getByRole('alert').filter({ hasText: other });
    await start.click();
    await expect(notice).toContainText(`마지막 기록은 ${other}에 있어`);
    await expect(notice).toContainText('「기동」을 눌러 확인하고');
    await expect(seen).toHaveCount(0);

    // With failover on the server takes no word: the way there is to save it as off.
    answer = refusal('fleet_pair.other_unknown', {});
    await start.click();
    await expect(notice.locator('[data-turn-off-first]')).toContainText('「끔」으로 저장한 뒤');
    await expect(seen).toHaveCount(0);

    // Its agent says that it is stopped, or nobody answers for it: either way both are told.
    const last = `${other}에서 응답한 주문 가운데 ${host}에 없는 것이 있을 수 있습니다`;
    const either = `마지막 기록이 ${other}에 있는지 ${host}에 있는지 알 수 없습니다`;
    for (const [code, last_records, lack] of [
      ['fleet_pair.other_unknown', 'other', last],
      ['fleet_pair.other_unknown', 'unknown', either],
      ['fleet_pair.takes_over', 'unknown', either],
      ['fleet_pair.takes_over', 'other', last],
    ]) {
      const goesOn = code === 'fleet_pair.takes_over' && last_records === 'other';
      answer = refusal(code, { confirmable: 'true', takes_over: 'true', last_records });
      await start.click();
      await expect(notice).toContainText(last_records === 'unknown' ? '어느 쪽에 있는지 알 수 없' : `${other}에 있`);
      await seen.click();
      const question = page.getByRole('dialog');
      await expect(question).toContainText('두 관제가 함께 로봇을 몹니다');
      await expect(question.locator('[data-may-lack-orders]')).toContainText(lack);
      if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${code}-${last_records}.png`, animations: 'disabled' });
      if (goesOn) {
        answer = { json: { id: main } };
        await question.getByRole('checkbox').check();
        await question.getByRole('button', { name: '기동', exact: true }).click();
      } else await question.getByRole('button', { name: '취소' }).click();
      await expect(question).toHaveCount(0);
    }
    expect(asked.at(-1)).toEqual({ verb: 'Start', confirmed_stopped: [backup] });
  } finally {
    await drop();
  }
});

test('software instance: installing a fleet that left its pair takes a word for each one that is silent', async ({ page, request }) => {
  test.skip(!(await serverUsesFixtureKey(request)), 'server not started with the e2e fixture OTA_PUBLIC_KEY; see the file header');
  const { hosts, installs, seriesId, drop } = await twoFleets(request, 'word-install', 'Stopped');
  const [host, other] = hosts;
  const [main, backup] = installs;
  const third = '00000000-0000-4000-8000-0000000000e3';
  const former = { former: 'true', confirmable: 'true' };
  try {
    const asked: unknown[] = [];
    const answers: object[] = [
      besideRefusal(false, host, other, backup, former),
      besideRefusal(false, host, 'e2e-word-third', third, former),
      { json: { id: main } },
    ];
    await page.route(`**/api/v1/sw-instances/${main}/install`, (route) => {
      asked.push(route.request().postDataJSON());
      return route.fulfill(answers.shift()!);
    });
    await openInstall(page, host);
    await page.getByRole('button', { name: '업데이트', exact: true }).click();
    await page.getByRole('combobox', { name: '버전' }).click();
    await page.getByRole('option', { name: '1.0.0' }).click();
    await page.getByRole('button', { name: '설치', exact: true }).click();

    const seen = page.locator('[data-other-fleet-seen]');
    const question = page.getByRole('dialog');
    const word = async (name: string) => {
      await expect(page.getByRole('alert').filter({ has: seen })).toContainText(`${name}의 관제와는 짝이 풀렸지만`);
      await seen.click();
      await expect(question).toContainText(`${name}의 관제가 아직 돌고 있으면`);
      await question.getByRole('checkbox').check();
      await question.getByRole('button', { name: '설치', exact: true }).click();
      await expect(question).toHaveCount(0);
    };
    await word(other);
    await word('e2e-word-third');
    await expect(page.getByText('설치가 끝났습니다.')).toBeVisible();
    const body = { package_id: seriesId, version: '1.0.0' };
    expect(asked).toEqual([
      body,
      { ...body, confirmed_stopped: [backup] },
      { ...body, confirmed_stopped: [backup, third] },
    ]);
  } finally {
    await drop();
  }
});

test('software instance: a word that a fleet was seen stopped goes with the install as it was asked, not with a form changed since', async ({ page, request }) => {
  test.skip(!(await serverUsesFixtureKey(request)), 'server not started with the e2e fixture OTA_PUBLIC_KEY; see the file header');
  const { hosts, installs, seriesId, drop } = await twoFleets(request, 'word-form', 'Stopped');
  const [host, other] = hosts;
  const [main, backup] = installs;
  try {
    await createRelease(request, seriesId, '1.1.0');
    await page.route(`**/api/v1/sw-instances/${main}/install`, (route) =>
      route.fulfill(besideRefusal(false, host, other, backup, { former: 'true', confirmable: 'true' })),
    );
    await openInstall(page, host);
    const seen = page.locator('[data-other-fleet-seen]');
    const version = page.getByRole('combobox', { name: '버전' });
    const pick = async (name: string) => {
      await version.click();
      await page.getByRole('option', { name }).click();
    };
    const install = page.getByRole('button', { name: '설치', exact: true });
    await page.getByRole('button', { name: '업데이트', exact: true }).click();
    await pick('1.0.0');
    await install.click();
    await expect(seen).toBeVisible();
    await pick('1.1.0');
    await expect(seen).toHaveCount(0);
    await install.click();
    await expect(seen).toBeVisible();
    await page.getByRole('button', { name: '취소', exact: true }).click();
    await expect(version).toHaveCount(0);
    await expect(seen).toHaveCount(0);
  } finally {
    await drop();
  }
});

test('software instance: what an install was refused for, and its open form, stay with that install', async ({ page, request }) => {
  test.skip(!(await serverUsesFixtureKey(request)), 'server not started with the e2e fixture OTA_PUBLIC_KEY; see the file header');
  const { hosts, installs, drop } = await twoFleets(request, 'word-row', 'Stopped');
  const [host, other] = hosts;
  const [main, backup] = installs;
  try {
    await page.route(`**/api/v1/sw-instances/${main}/control`, (route) =>
      route.fulfill(besideRefusal(false, host, other, backup, { confirmable: 'true' })),
    );
    await openInstall(page, host);
    await page.getByRole('button', { name: '업데이트', exact: true }).click();
    await page.getByRole('button', { name: '기동', exact: true }).click();
    const seen = page.locator('[data-other-fleet-seen]');
    await expect(seen).toBeVisible();
    await page.getByPlaceholder('호스트 · 개체 이름 · 주소로 찾기').fill('e2e-word-row');
    await page.getByRole('row').filter({ hasText: other }).click();
    await expect(page.getByRole('heading', { name: other })).toBeVisible();
    await expect(seen).toHaveCount(0);
    await expect(page.getByRole('combobox', { name: '버전' })).toHaveCount(0);
  } finally {
    await drop();
  }
});

test('software instance: a crash loop reads as its glyph, start stands out and stop is closed', async ({
  page,
  request,
}) => {
  test.skip(
    !(await serverUsesFixtureKey(request)),
    'server not started with the e2e fixture OTA_PUBLIC_KEY; see the file header',
  );
  const token = await developerToken(request);
  const auth = { headers: { Authorization: `Bearer ${token!}` } };
  const host = 'e2e-crash-loop-host';
  const seriesId = await createSeries(request, 'e2e-crash-loop-pkg');
  let instanceId: string | null = null;
  try {
    const releaseId = await createRelease(request, seriesId, '1.0.0');
    const release = (await (await request.get(`/api/v1/sw-releases/${releaseId}`, auth)).json()) as {
      artifacts: { id: string }[];
    };
    const created = await request.post('/api/v1/sw-instances', {
      ...auth,
      data: { artifact_id: release.artifacts[0].id, host_name: host, organization_id: null, state: 'CrashLoop' },
    });
    expect(created.status(), await created.text()).toBe(201);
    instanceId = ((await created.json()) as { id: string }).id;

    await page.goto('/master/sw-packages');
    await page.getByRole('tab', { name: '설치본', exact: true }).click();
    await page.getByPlaceholder('호스트 · 개체 이름 · 주소로 찾기').fill(host);
    const row = page.getByRole('row').filter({ hasText: host });
    await expect(row.getByRole('img', { name: '반복 죽음' })).toBeVisible();
    await row.click();

    const start = page.getByRole('button', { name: '기동', exact: true });
    await expect(start).toBeEnabled();
    await expect(start).toHaveClass(/MuiButton-contained/);
    await expect(page.getByRole('button', { name: '정지', exact: true })).toBeDisabled();
  } finally {
    if (instanceId) await request.delete(`/api/v1/test-support/sw-instances/${instanceId}`, auth);
    await dropSeries(request, seriesId);
  }
});

test('software instance: a crash loop stands in the alarm tab under the Solution server and opens its install', async ({
  page,
  request,
}) => {
  test.skip(
    !(await serverUsesFixtureKey(request)),
    'server not started with the e2e fixture OTA_PUBLIC_KEY; see the file header',
  );
  const token = await developerToken(request);
  const auth = { headers: { Authorization: `Bearer ${token!}` } };
  const host = 'e2e-crash-loop-bell-host';
  const seriesId = await createSeries(request, 'e2e-crash-loop-bell-pkg');
  let instanceId: string | null = null;
  try {
    const releaseId = await createRelease(request, seriesId, '1.0.0');
    const release = (await (await request.get(`/api/v1/sw-releases/${releaseId}`, auth)).json()) as {
      artifacts: { id: string }[];
    };
    const created = await request.post('/api/v1/sw-instances', {
      ...auth,
      data: { artifact_id: release.artifacts[0].id, host_name: host, organization_id: null, state: 'CrashLoop' },
    });
    expect(created.status(), await created.text()).toBe(201);
    instanceId = ((await created.json()) as { id: string }).id;

    // Off the fleet view the bell is the way in: it opens the active alarms.
    await page.goto('/master/users');
    await page.getByTestId('appbar-alarms').click();
    await page.waitForURL('**/fleet');
    const section = page.locator('[data-crash-loops]');
    await expect(section).toContainText('솔루션 서버 · 소프트웨어');
    const row = section.locator(`[data-crash-loop="${instanceId}"]`);
    await expect(row).toContainText(host);
    await expect(row).toContainText('반복 죽음');
    await expect(row).toContainText('e2e-crash-loop-bell-pkg 1.0.0');

    await row.click();
    await page.waitForURL('**/master/sw-packages');
    await expect(page.getByRole('tab', { name: '설치본', exact: true })).toHaveAttribute('aria-selected', 'true');
    await expect(page.getByRole('combobox', { name: '상태' })).toHaveText('반복 죽음');
    await expect(page.getByRole('row').filter({ hasText: host })).toBeVisible();
    // The install is picked, so its start is there without a click on the row.
    await expect(page.getByRole('button', { name: '기동', exact: true })).toBeEnabled();
  } finally {
    if (instanceId) await request.delete(`/api/v1/test-support/sw-instances/${instanceId}`, auth);
    await dropSeries(request, seriesId);
  }
});

/**
 * The alarm tab lists every crash loop, read across all pages, while the install list shows twenty
 * rows a page. An install past the first page opens with its detail all the same.
 */
test('software instance: a crash loop past the first page of installs opens with its detail', async ({
  page,
  request,
}) => {
  test.skip(
    !(await serverUsesFixtureKey(request)),
    'server not started with the e2e fixture OTA_PUBLIC_KEY; see the file header',
  );
  const token = await developerToken(request);
  const auth = { headers: { Authorization: `Bearer ${token!}` } };
  // Fixed names, so first remove what a crashed previous run left behind.
  const hostPrefix = 'e2e-crash-loop-page-host-';
  const leftInstalls = (await (
    await request.get(`/api/v1/sw-instances?page_size=100&filter[host_name]=${hostPrefix}`, auth)
  ).json()) as { items: { id: string }[] };
  for (const { id } of leftInstalls.items) await request.delete(`/api/v1/test-support/sw-instances/${id}`, auth);
  const leftSeries = (await (
    await request.get('/api/v1/sw-packages?filter[name]=e2e-crash-loop-page-pkg', auth)
  ).json()) as { items: { id: string }[] };
  for (const { id } of leftSeries.items) await dropSeries(request, id);
  const seriesId = await createSeries(request, 'e2e-crash-loop-page-pkg');
  const instanceIds: string[] = [];
  try {
    const releaseId = await createRelease(request, seriesId, '1.0.0');
    const release = (await (await request.get(`/api/v1/sw-releases/${releaseId}`, auth)).json()) as {
      artifacts: { id: string }[];
    };
    for (let i = 1; i <= 21; i += 1) {
      const host = `${hostPrefix}${String(i).padStart(2, '0')}`;
      const created = await request.post('/api/v1/sw-instances', {
        ...auth,
        data: { artifact_id: release.artifacts[0].id, host_name: host, organization_id: null, state: 'CrashLoop' },
      });
      expect(created.status(), await created.text()).toBe(201);
      instanceIds.push(((await created.json()) as { id: string }).id);
    }
    // The list sorts by creation, so the last one made is on the second page.
    const lastId = instanceIds[instanceIds.length - 1];

    await page.goto('/master/users');
    await page.getByTestId('appbar-alarms').click();
    await page.waitForURL('**/fleet');
    await page.locator(`[data-crash-loops] [data-crash-loop="${lastId}"]`).click();
    await page.waitForURL('**/master/sw-packages');
    await expect(page.getByRole('combobox', { name: '상태' })).toHaveText('반복 죽음');
    await expect(page.getByRole('row').filter({ hasText: 'e2e-crash-loop-page-host-21' })).toBeVisible();
    await expect(page.getByRole('button', { name: '기동', exact: true })).toBeEnabled();
  } finally {
    for (const id of instanceIds) await request.delete(`/api/v1/test-support/sw-instances/${id}`, auth);
    await dropSeries(request, seriesId);
  }
});

test('software instance: an unanswered crash loop ask reads as unknown, not as none', async ({ page }) => {
  await page.route(
    (url) => url.pathname === '/api/v1/sw-instances' && url.searchParams.get('filter[state]') === 'CrashLoop',
    (route) => route.fulfill({ status: 503, body: '' }),
  );
  await page.goto('/master/users');
  const bell = page.getByTestId('appbar-alarms');
  await expect(bell).toHaveAccessibleName(/소프트웨어 설치본 상태 모름/);
  await bell.click();
  await page.waitForURL('**/fleet');
  await expect(page.locator('[data-crash-loops-unknown]')).toHaveText(
    '솔루션 서버가 답하지 않아 반복 죽음 여부를 모릅니다',
  );
});

/** A discovery candidate as the server lists it; only the fields a test changes are passed. */
function discoveryCandidate(agentId: string, hostName: string, extra: Record<string, unknown> = {}) {
  return {
    agent_id: agentId,
    agent_version: '1.4.0',
    already_registered: false,
    clone_addresses: [],
    control_port: 47412,
    discovered_at: '2026-10-03T09:00:00Z',
    host_address: '10.20.4.11',
    host_name: hostName,
    os: 'linux',
    owned_elsewhere: false,
    owner_server_id: null,
    owner_server_name: null,
    protocol_version: 1,
    via: ['udp'],
    ...extra,
  };
}

test('software tabs: the count of a tab arriving late moves no other tab', async ({ page }) => {
  let arrive = () => {};
  const held = new Promise<void>((resolve) => (arrive = resolve));
  await page.route(/page_size=1(&|$)/, async (route) => {
    await held;
    await route.continue();
  });
  await page.goto('/master/sw-packages');
  const tab = page.getByRole('tab', { name: '발견', exact: true });
  const before = (await tab.boundingBox())!;
  await page.mouse.move(before.x + before.width / 2, before.y + before.height / 2);
  await page.mouse.down();
  arrive();
  await expect(page.getByRole('tab', { name: '패키지' }).getByText(/^[0-9]+$/)).toBeVisible();
  await expect(page.getByRole('tab', { name: '업데이트 기록' }).getByText(/^[0-9]+$/)).toBeVisible();
  expect((await tab.boundingBox())!.x).toBe(before.x);
  await page.mouse.up();
  await expect(tab).toHaveAttribute('aria-selected', 'true');
});

test('software discovery: a Manager reads the candidates but sees no scan, approve, register or rebind', async ({
  browser,
  request,
  cleanup,
}) => {
  const username = 'e2e-discovery-manager';
  const password = 'e2e-discovery-manager-pw-1';
  cleanup.track('users', username);
  await cleanup.reclaim();
  const token = await apiToken(request);
  const created = await request.post('/api/v1/users', {
    headers: { Authorization: `Bearer ${token}` },
    data: { username, password, role: 'Manager' },
  });
  expect(created.status(), await created.text()).toBe(201);

  // Candidates come only from live agents answering a scan, so the list is intercepted. Any write
  // the page sends (scan, host-info, approve, rebind) is recorded: a Manager must send none.
  const writes: string[] = [];
  const context = await browser.newContext({ storageState: { cookies: [], origins: [] } });
  const page = await context.newPage();
  try {
    await page.route('**/api/v1/agent-discovery/**', (route: Route) => {
      const sent = route.request();
      if (sent.method() !== 'GET') {
        writes.push(new URL(sent.url()).pathname);
        return route.fulfill({ status: 403, contentType: 'application/json', body: '{}' });
      }
      return route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify([
          discoveryCandidate('e2e-agent-plain', 'e2e-disc-plain'),
          discoveryCandidate('e2e-agent-held', 'e2e-disc-held', {
            host_address: '10.20.4.12',
            owned_elsewhere: true,
            owner_server_name: 'e2e-other-server',
          }),
        ]),
      });
    });

    await loginAs(page, username, password);
    await page.goto('/master/sw-packages');
    await page.getByRole('tab', { name: '발견', exact: true }).click();

    // Reading stays: the candidate list and its search.
    await expect(page.getByRole('button', { name: /e2e-disc-plain/ })).toBeVisible();
    await expect(page.getByRole('button', { name: /e2e-disc-held/ })).toBeVisible();
    await expect(page.getByPlaceholder('호스트 이름 · 주소로 찾기')).toBeVisible();
    // Scanning and manual registration are Administrator writes, so neither is offered.
    await expect(page.getByRole('button', { name: '다시 검색' })).toHaveCount(0);
    await expect(page.getByRole('button', { name: /주소로 직접 등록/ })).toHaveCount(0);

    // A candidate another server holds: the warning is read, the take-over choice is not offered.
    await page.getByRole('button', { name: /e2e-disc-held/ }).click();
    await expect(page.getByText('이 호스트는 다른 서버 「e2e-other-server」에 등록돼 있습니다.')).toBeVisible();
    await expect(page.getByRole('checkbox', { name: '이 서버로 가져온다' })).toHaveCount(0);

    // A plain candidate: no bind choice, no approve form, no action buttons.
    await page.getByRole('button', { name: /e2e-disc-plain/ }).click();
    await expect(page.getByRole('button', { name: '새 설치본으로' })).toHaveCount(0);
    await expect(page.getByRole('button', { name: '기존 설치본에 잇기' })).toHaveCount(0);
    await expect(page.getByRole('button', { name: '설치본으로 등록' })).toHaveCount(0);
    await expect(page.getByRole('button', { name: '이 설치본에 잇기' })).toHaveCount(0);
    await expect(page.getByRole('button', { name: '주소로 등록', exact: true })).toHaveCount(0);
    await expect(page.getByText('호스트당 한 번')).toHaveCount(0);

    expect(writes).toEqual([]);
  } finally {
    await context.close();
  }
});

test('software discovery: a host enrolled here before is approved by enrolling it again', async ({ page, request }) => {
  const seriesId = await createSeries(request, 'e2e-enrolled-before');
  try {
    await createRelease(request, seriesId, '1.0.0');
    // No agent runs in the suite, so the candidate and the agent's refusal are intercepted.
    const approvals: boolean[] = [];
    await page.route('**/api/v1/agent-discovery/**', (route: Route) => {
      const sent = route.request();
      const path = new URL(sent.url()).pathname;
      if (path.endsWith('/approve')) {
        const { take_over: takeOver } = sent.postDataJSON() as { take_over: boolean };
        approvals.push(takeOver);
        return takeOver
          ? route.fulfill({ status: 201, json: { id: 'x', host_name: 'e2e-disc-again', state: 'Running', source: 'Discovered' } })
          : route.fulfill({ status: 409, json: { error: 'enrolled here before', reason_code: 'agent.enrolled_here_before' } });
      }
      if (path.endsWith('/host-info')) {
        return route.fulfill({ status: 502, json: { error: 'the agent hung up' } });
      }
      return route.fulfill({ status: 200, json: [discoveryCandidate('e2e-agent-again', 'e2e-disc-again')] });
    });

    await page.goto('/master/sw-packages');
    await page.getByRole('tab', { name: '발견', exact: true }).click();
    await page.getByRole('button', { name: /e2e-disc-again/ }).click();
    // The hardware read says why it failed.
    await expect(page.getByText('사양을 읽지 못했습니다: the agent hung up')).toBeVisible();

    await page.getByRole('button', { name: '서버', exact: true }).click();
    await page.getByRole('combobox', { name: '설치된 에이전트 릴리즈' }).click();
    await page.getByRole('option', { name: /e2e-enrolled-before/ }).click();
    const again = page.getByRole('checkbox', { name: '이 서버에 다시 등록한다' });
    await expect(again).toHaveCount(0);
    const approve = page.getByRole('button', { name: '설치본으로 등록' });
    await approve.click();

    // The refusal opens the way through, and the button waits for the choice.
    await expect(page.getByText('이 호스트는 예전 승인으로 이미 이 서버에 등록돼 있는데')).toBeVisible();
    // What it changes for good is said before the choice is made.
    await expect(page.getByText('예전 등록의 제어 권한이 바로 무효가 되고, 되돌릴 수 없습니다')).toBeVisible();
    await expect(approve).toBeDisabled();
    await again.check();
    await approve.click();
    await expect.poll(() => approvals).toEqual([false, true]);
    await expect(again).toHaveCount(0);
  } finally {
    await dropSeries(request, seriesId);
  }
});

test('software discovery: while a host is being approved no other is picked, so a refusal stays under its own', async ({ page, request }) => {
  const seriesId = await createSeries(request, 'e2e-approve-held');
  try {
    await createRelease(request, seriesId, '1.0.0');
    let refuse = () => {};
    const held = new Promise<void>((resolve) => (refuse = resolve));
    await page.route('**/api/v1/agent-discovery/**', async (route: Route) => {
      const path = new URL(route.request().url()).pathname;
      if (path.endsWith('/approve')) {
        await held;
        return route.fulfill({ status: 500, json: { error: 'the ledger is locked' } });
      }
      if (path.endsWith('/host-info')) return route.fulfill({ status: 502, json: { error: 'the agent hung up' } });
      return route.fulfill({
        status: 200,
        json: [discoveryCandidate('e2e-agent-one', 'e2e-disc-one'), discoveryCandidate('e2e-agent-two', 'e2e-disc-two')],
      });
    });
    await page.goto('/master/sw-packages');
    await page.getByRole('tab', { name: '발견', exact: true }).click();
    const one = page.getByRole('button', { name: /e2e-disc-one/ });
    const two = page.getByRole('button', { name: /e2e-disc-two/ });
    await one.click();
    await page.getByRole('button', { name: '서버', exact: true }).click();
    await page.getByRole('combobox', { name: '설치된 에이전트 릴리즈' }).click();
    await page.getByRole('option', { name: /e2e-approve-held/ }).click();
    await page.getByRole('button', { name: '설치본으로 등록' }).click();
    await expect(two).toBeDisabled();
    // Nor does a search or a rescan take the host away before its answer.
    const search = page.getByRole('textbox', { name: '호스트 이름 · 주소로 찾기' });
    const rescan = page.getByRole('button', { name: '다시 검색' });
    await expect(search).toBeDisabled();
    await expect(rescan).toBeDisabled();

    refuse();
    await expect(page.getByText('the ledger is locked')).toBeVisible();
    await expect(one).toHaveAttribute('aria-pressed', 'true');
    await expect(search).toBeEnabled();
    await expect(rescan).toBeEnabled();
    // Picked now, the other host carries none of it.
    await two.click();
    await expect(page.getByText('the ledger is locked')).toHaveCount(0);
  } finally {
    await dropSeries(request, seriesId);
  }
});

test('software discovery: no host is approved while a scan is about to replace the list', async ({ page, request }) => {
  const seriesId = await createSeries(request, 'e2e-approve-scan');
  try {
    await createRelease(request, seriesId, '1.0.0');
    let answer = () => {};
    const held = new Promise<void>((resolve) => (answer = resolve));
    await page.route('**/api/v1/agent-discovery/**', async (route: Route) => {
      const path = new URL(route.request().url()).pathname;
      if (path.endsWith('/host-info')) return route.fulfill({ status: 502, json: { error: 'the agent hung up' } });
      if (path.endsWith('/scan')) await held;
      return route.fulfill({ status: 200, json: [discoveryCandidate('e2e-agent-one', 'e2e-disc-one')] });
    });
    await page.goto('/master/sw-packages');
    await page.getByRole('tab', { name: '발견', exact: true }).click();
    await page.getByRole('button', { name: /e2e-disc-one/ }).click();
    await page.getByRole('button', { name: '서버', exact: true }).click();
    await page.getByRole('combobox', { name: '설치된 에이전트 릴리즈' }).click();
    await page.getByRole('option', { name: /e2e-approve-scan/ }).click();
    const approve = page.getByRole('button', { name: '설치본으로 등록' });
    await expect(approve).toBeEnabled();

    await page.getByRole('button', { name: '다시 검색' }).click();
    await expect(approve).toBeDisabled();
    answer();
    await expect(approve).toBeEnabled();
  } finally {
    await dropSeries(request, seriesId);
  }
});

test('software discovery: a scan asks the addresses and by the settings given, and the server\'s own when none are', async ({
  page,
}) => {
  const asked: unknown[] = [];
  await page.route('**/api/v1/agent-discovery/**', (route: Route) => {
    if (new URL(route.request().url()).pathname.endsWith('/scan')) asked.push(route.request().postDataJSON());
    return route.fulfill({ status: 200, json: [] });
  });
  await page.goto('/master/sw-packages');
  await page.getByRole('tab', { name: '발견', exact: true }).click();
  const targets = page.getByRole('textbox', { name: '이번 검색에서 찾을 주소' });
  const rescan = page.getByRole('button', { name: '다시 검색' });

  await rescan.click();
  await expect.poll(() => asked).toEqual([{}]);

  // What the server would refuse is named before it is sent, by the button and by Enter alike.
  await targets.fill('10.20.4.12, robot-01');
  await expect(page.getByText('「robot-01」은(는) IPv4 주소가 아닙니다')).toBeVisible();
  await expect(rescan).toBeDisabled();
  await targets.press('Enter');

  await targets.fill('10.20.4.12, 10.20.5.255');
  await page.getByRole('button', { name: '고급', exact: true }).click();
  await page.getByRole('textbox', { name: '에이전트 포트' }).fill('27500');
  await page.getByRole('textbox', { name: '답을 기다리는 시간(초)' }).fill('2.5');
  await page.getByRole('combobox', { name: 'mDNS 검색' }).click();
  await page.getByRole('option', { name: '사용 안 함' }).click();
  await targets.press('Enter');
  await expect
    .poll(() => asked.slice(1))
    .toEqual([{ targets: ['10.20.4.12', '10.20.5.255'], port: 27500, window_ms: 2500, mdns: false }]);

  // Folded again, the row still says how many settings are in force.
  await page.getByRole('button', { name: '고급 · 3개 지정' }).click();
  await expect(page.getByRole('textbox', { name: '에이전트 포트' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: '고급 · 3개 지정' })).toBeVisible();
});

test('software discovery: a candidate list that cannot be read is not an empty one', async ({ page }) => {
  await page.route('**/api/v1/agent-discovery/candidates', (route: Route) =>
    route.fulfill({ status: 500, json: { error: 'the ledger is locked' } }),
  );
  await page.goto('/master/sw-packages');
  await page.getByRole('tab', { name: '발견', exact: true }).click();
  await expect(page.getByText('후보 목록을 읽지 못했습니다: the ledger is locked')).toBeVisible();
  await expect(page.getByText('답한 호스트가 없습니다')).toHaveCount(0);
});

test('software autostart: a package value is confirmed with the installs that keep their own, and an install follows it again', async ({
  page,
  request,
}) => {
  test.skip(
    !(await serverUsesFixtureKey(request)),
    'server not started with the e2e fixture OTA_PUBLIC_KEY; see the file header',
  );
  const token = await developerToken(request);
  const auth = { headers: { Authorization: `Bearer ${token!}` } };
  const host = 'e2e-autostart-host';
  const drive = 'e2e-autostart-drive';
  const fleet = 'e2e-autostart-fleet';
  const seriesIds: string[] = [];
  const instanceIds: string[] = [];
  try {
    // One host: a supervisor row and two installs under it, the second package already set to start at 10.
    const register = async (series: string, body: Record<string, unknown>) => {
      const seriesId = await createSeries(request, series);
      seriesIds.push(seriesId);
      const releaseId = await createRelease(request, seriesId, '1.0.0');
      const release = (await (await request.get(`/api/v1/sw-releases/${releaseId}`, auth)).json()) as {
        artifacts: { id: string }[];
      };
      const created = await request.post('/api/v1/sw-instances', {
        ...auth,
        data: { artifact_id: release.artifacts[0].id, host_name: host, organization_id: null, ...body },
      });
      expect(created.status(), await created.text()).toBe(201);
      const id = ((await created.json()) as { id: string }).id;
      instanceIds.unshift(id);
      return { seriesId, id };
    };
    const supervisor = await register('e2e-autostart-agent', {});
    const driveRow = await register(drive, { agent_instance_id: supervisor.id });
    const fleetRow = await register(fleet, { agent_instance_id: supervisor.id });
    const put = async (path: string, data: Record<string, unknown>) => {
      const res = await request.put(`/api/v1${path}`, { ...auth, data });
      expect(res.status(), await res.text()).toBe(200);
    };
    await put(`/sw-packages/${fleetRow.seriesId}/autostart`, {
      enabled: true,
      start_delay_secs: 0,
      start_order: 10,
      after_agent_restart: false,
    });
    await put(`/sw-instances/${driveRow.id}/autostart`, { start_delay_secs: 30 });

    // Package card: the value reaches one host; an order out of range blocks saving.
    await page.goto('/master/sw-packages');
    await page.getByPlaceholder('이름으로 검색…').fill(drive);
    await rowByName(page, drive).click();
    const section = page.getByTestId('autostart-section');
    await expect(section.getByText('호스트 1대')).toBeVisible();
    await page.getByTestId('detail-edit').click();
    await section.getByRole('group', { name: '자동 시작', exact: true }).getByRole('button', { name: '켬' }).click();
    await section.getByTestId('autostart-start_order').fill('10000');
    await expect(section.getByText('0–9999')).toBeVisible();
    await expect(page.getByTestId('edit-toggle-save')).toBeDisabled();
    await section.getByTestId('autostart-start_order').fill('20');
    await section.getByTestId('autostart-start_delay_secs').fill('5');
    await expect(section.getByTestId('autostart-neighbors')).toContainText(`앞 ${fleet}`);

    // The confirmation names what changes and the install that keeps its own delay.
    await page.getByTestId('edit-toggle-save').click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByText(`${drive} 를 가진 호스트 1대에 곧바로 보냅니다.`)).toBeVisible();
    await expect(dialog.getByTestId('autostart-change-start_order')).toHaveText('20');
    await expect(dialog.getByTestId('autostart-kept')).toContainText(host);
    await expect(dialog.getByTestId('autostart-kept')).toContainText('시작 지연');
    // A save the server refuses says so and keeps the edit; the next try goes through.
    await page.route(
      '**/api/v1/sw-packages/*/autostart',
      (route) =>
        route.request().method() === 'PUT'
          ? route.fulfill({ status: 503, json: { error: 'autostart save failed' } })
          : route.fallback(),
      { times: 1 },
    );
    await dialog.getByTestId('autostart-confirm-save').click();
    await expect(page.getByText(/요청이 실패했습니다: .*autostart save failed/)).toBeVisible();
    await expect(page.getByTestId('detail-editing')).toBeVisible();
    await expect(section.getByTestId('autostart-start_order')).toHaveValue('20');
    await page.getByTestId('edit-toggle-save').click();
    await dialog.getByTestId('autostart-confirm-save').click();
    await expect(page.getByTestId('detail-editing')).toHaveCount(0);
    await expect(section.getByTestId('autostart-row-enabled')).toContainText('켬');

    // Install list and card: the effective value, which field is its own, and its neighbour on the host.
    await page.getByRole('tab', { name: '설치본', exact: true }).click();
    await page.getByPlaceholder('호스트 · 개체 이름 · 주소로 찾기').fill(host);
    const row = page.getByRole('row').filter({ hasText: drive });
    await expect(row).toContainText('켬');
    await expect(row).toContainText('이 설치본만');
    await row.click();
    await expect(section.getByText('이 설치본만 1칸')).toBeVisible();
    await expect(section.getByTestId('autostart-row-start_delay_secs')).toContainText('30 초');
    await expect(section.getByTestId('autostart-row-start_delay_secs')).toContainText('공통값 5 초');
    await expect(section.getByTestId('autostart-neighbors')).toContainText(`이 호스트 — 앞 ${fleet}`);

    // Switching the field back to the package value drops the install's own value.
    await page.getByTestId('detail-edit').click();
    await section.getByRole('checkbox', { name: '시작 지연 — 이 설치본만' }).click();
    await page.getByTestId('edit-toggle-save').click();
    await expect(page.getByText(`${host} 의 자동 시작을 저장했습니다.`)).toBeVisible();
    await expect(section.getByTestId('autostart-row-start_delay_secs')).toContainText('5 초');
    await expect(section.getByTestId('autostart-row-start_delay_secs')).toContainText('공통값');
    await expect(row).not.toContainText('이 설치본만');
  } finally {
    for (const id of instanceIds) await request.delete(`/api/v1/test-support/sw-instances/${id}`, auth);
    for (const id of seriesIds) await dropSeries(request, id);
  }
});

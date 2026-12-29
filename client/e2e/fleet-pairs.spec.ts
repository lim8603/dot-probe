import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { apiToken } from './helpers';

/**
 * The fleet pair screen: each redundant pair this server witnesses, who holds its lease and how its
 * standby database stands, the solutions that run on it, each host's ledger database, and adding and
 * removing a pair. See ADR-082.
 */

const at = '2026-12-04T09:00:00Z';
const pair = (over: Record<string, unknown>) => ({
  id: '00000000-0000-4000-8000-0000000000a1',
  name: 'pair',
  main_host: 'fleet-1a',
  backup_host: 'fleet-1b',
  held: false,
  holder_host: null,
  generation: 0,
  standby_db: 'unknown',
  main_db: null,
  backup_db: null,
  main_install_id: null,
  backup_install_id: null,
  used_by: [],
  settings: null,
  main_sent: null,
  backup_sent: null,
  main_awaits_install: false,
  backup_awaits_install: false,
  min_lease_ttl_secs: 5,
  max_lease_ttl_secs: 300,
  default_lease_ttl_secs: 10,
  updated_at: at,
  ...over,
});

test('a pair in use reads who holds it, its standby database and its solutions, and cannot be removed', async ({ page }) => {
  const pairs = [
    pair({
      id: '00000000-0000-4000-8000-0000000000a1',
      name: '1층 관제',
      held: true,
      holder_host: 'fleet-1b',
      generation: 12,
      standby_db: 'behind',
      main_db: { url: 'postgres://fleet:***@10.0.1.21:5432/fleet' },
      main_install_id: '00000000-0000-4000-8000-0000000000c1',
      backup_install_id: '00000000-0000-4000-8000-0000000000c2',
      used_by: [{ id: '00000000-0000-4000-8000-0000000000d1', name: '라인 A' }],
    }),
    pair({ id: '00000000-0000-4000-8000-0000000000a2', name: '검증 관제', main_host: 'fleet-qa1', backup_host: 'fleet-qa2' }),
  ];
  await page.route('**/api/v1/fleet-pairs', (route) =>
    route.request().method() === 'GET'
      ? route.fulfill({ contentType: 'application/json', body: JSON.stringify(pairs) })
      : route.fallback(),
  );

  await page.goto('/fleet-pairs');
  await expect(page.getByRole('heading', { name: '관제 이중화', exact: true })).toBeVisible();
  const row = (name: string) => page.getByRole('row').filter({ hasText: name });

  // Who holds the lease is named by role and host; nobody holding reads so.
  await expect(row('1층 관제')).toContainText('백업 · fleet-1b');
  await expect(row('1층 관제')).toContainText('뒤처짐');
  await expect(row('검증 관제')).toContainText('아무도 안 쥠');
  await expect(row('검증 관제')).toContainText('모름');

  // A pair a solution runs on, or one whose fleet holds the lease, cannot be removed.
  await expect(row('1층 관제').getByRole('button', { name: '삭제' })).toBeDisabled();
  await expect(row('검증 관제').getByRole('button', { name: '삭제' })).toBeEnabled();

  await row('1층 관제').click();
  const detail = page.locator('[data-fleet-pair-detail]');
  await expect(detail.locator('[data-pair-side="backup"]')).toContainText('쥠');
  await expect(detail.locator('[data-pair-side="main"]')).not.toContainText('쥠');
  await expect(detail.locator('[data-pair-side="main"]')).toContainText('postgres://fleet:***@10.0.1.21:5432/fleet');
  await expect(detail.locator('[data-pair-side="backup"] [data-pair-db]')).toHaveText('—');
  await expect(detail.getByRole('link', { name: '라인 A' })).toHaveAttribute(
    'href',
    '/solutions/00000000-0000-4000-8000-0000000000d1',
  );

  // A pair made by hand names no install and no solution.
  await row('검증 관제').click();
  await expect(detail.locator('[data-pair-side="main"] [data-pair-install]')).toHaveText('없음');
  await expect(detail.locator('[data-pair-users]')).toContainText('없음');
});

test('a pair is added, its databases set and cleared, and removed', async ({ page, request }) => {
  const name = 'e2e-pair';
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const leftovers = async () => {
    const list = (await (await request.get('/api/v1/fleet-pairs', auth)).json()) as { id: string; name: string }[];
    for (const p of list.filter((p) => p.name === name)) {
      await request.delete(`/api/v1/fleet-pairs/${p.id}`, auth);
    }
  };
  await leftovers();

  try {
    await page.goto('/fleet-pairs');
    await page.getByRole('button', { name: '추가' }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByLabel('이름').fill(name);
    await dialog.getByLabel('메인 호스트').fill('e2e-host-a');
    await dialog.getByLabel('백업 호스트').fill('E2E-HOST-A');
    // The server takes host names case-insensitively, so the same host twice is caught here first.
    await expect(dialog.getByText('메인과 백업은 다른 호스트여야 합니다')).toBeVisible();
    await expect(dialog.getByRole('button', { name: '추가' })).toBeDisabled();
    await dialog.getByLabel('백업 호스트').fill('e2e-host-b');
    await dialog.getByRole('button', { name: '추가' }).click();
    await expect(dialog).toBeHidden();

    // The new pair opens: nobody holds it and no database is set.
    const detail = page.locator('[data-fleet-pair-detail]');
    await expect(detail).toContainText(name);
    await expect(detail).toContainText('아무도 안 쥠');

    await detail.getByRole('button', { name: '편집' }).click();
    const mainDb = page.getByLabel('메인 DB 주소');
    await mainDb.fill('mysql://nope');
    await page.getByRole('button', { name: '저장' }).click();
    await expect(page.getByText('postgres:// 또는 postgresql:// 로 시작해야 합니다')).toBeVisible();
    await mainDb.fill('postgres://fleet:secret@10.9.0.1:5432/fleet');
    await page.getByRole('button', { name: '저장' }).click();
    // The password comes back masked; the URL is kept.
    await expect(detail.locator('[data-pair-side="main"] [data-pair-db]')).toHaveText('postgres://fleet:***@10.9.0.1:5432/fleet');

    // The edit starts from the masked URL, which the server takes back as the stored one; emptying a
    // field clears it.
    await detail.getByRole('button', { name: '편집' }).click();
    await expect(page.getByLabel('메인 DB 주소')).toHaveValue('postgres://fleet:***@10.9.0.1:5432/fleet');
    await page.getByLabel('백업 DB 주소').fill('postgresql://fleet:other@10.9.0.2/fleet');
    await page.getByRole('button', { name: '저장' }).click();
    await expect(detail.locator('[data-pair-side="backup"] [data-pair-db]')).toHaveText('postgresql://fleet:***@10.9.0.2/fleet');
    await detail.getByRole('button', { name: '편집' }).click();
    await page.getByLabel('백업 DB 주소').fill('');
    await page.getByRole('button', { name: '저장' }).click();
    await expect(detail.locator('[data-pair-side="backup"] [data-pair-db]')).toHaveText('—');
    await expect(detail.locator('[data-pair-side="main"] [data-pair-db]')).toHaveText('postgres://fleet:***@10.9.0.1:5432/fleet');

    const stored = (await (await request.get('/api/v1/fleet-pairs', auth)).json()) as { name: string; main_db: { url: string } | null }[];
    expect(stored.find((p) => p.name === name)?.main_db?.url).toBe('postgres://fleet:***@10.9.0.1:5432/fleet');

    await page.getByRole('row').filter({ hasText: name }).getByRole('button', { name: '삭제' }).click();
    await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
    await expect(page.getByRole('row').filter({ hasText: name })).toHaveCount(0);
  } finally {
    await leftovers();
  }
});

test('a database save sends only the fields it changed, and a masked password the server refuses is said on its field', async ({
  page,
  request,
}) => {
  const name = 'e2e-pair-race';
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const leftovers = async () => {
    const list = (await (await request.get('/api/v1/fleet-pairs', auth)).json()) as { id: string; name: string }[];
    for (const p of list.filter((p) => p.name === name)) {
      await request.delete(`/api/v1/fleet-pairs/${p.id}`, auth);
    }
  };
  await leftovers();

  try {
    const created = await request.post('/api/v1/fleet-pairs', {
      ...auth,
      data: { name, main_host: 'e2e-race-a', backup_host: 'e2e-race-b' },
    });
    expect(created.status()).toBe(201);
    const id = ((await created.json()) as { id: string }).id;
    const setDatabases = async (data: Record<string, unknown>) =>
      expect((await request.put(`/api/v1/fleet-pairs/${id}/databases`, { ...auth, data })).status()).toBe(200);
    await setDatabases({ main: { url: 'postgres://fleet:secret@10.9.1.1/fleet' } });

    await page.goto('/fleet-pairs');
    await page.getByRole('row').filter({ hasText: name }).click();
    const detail = page.locator('[data-fleet-pair-detail]');
    const shown = (side: 'main' | 'backup') => detail.locator(`[data-pair-side="${side}"] [data-pair-db]`);
    await expect(shown('main')).toHaveText('postgres://fleet:***@10.9.1.1/fleet');

    // Another sets the backup database while this edit is open; this one changes the main only, and
    // its save leaves the backup as the other set it.
    await detail.getByRole('button', { name: '편집' }).click();
    await setDatabases({ backup: { url: 'postgres://fleet:other@10.9.1.2/fleet' } });
    const mainDb = page.getByLabel('메인 DB 주소');
    await mainDb.fill('postgres://fleet:new@10.9.1.3/fleet');
    await page.getByRole('button', { name: '저장' }).click();
    await expect(shown('main')).toHaveText('postgres://fleet:***@10.9.1.3/fleet');
    await expect(shown('backup')).toHaveText('postgres://fleet:***@10.9.1.2/fleet');

    // A new address around the masked password is refused: the edit ends, the pair is read again and
    // the field shows what is stored now (here changed elsewhere since the edit began) and why.
    await detail.getByRole('button', { name: '편집' }).click();
    await setDatabases({ main: { url: 'postgres://fleet:third@10.9.1.5/fleet' } });
    await mainDb.fill('postgres://fleet:***@10.9.1.4/fleet');
    await page.getByRole('button', { name: '저장' }).click();
    await expect(mainDb).toHaveCount(0);
    await expect(shown('main')).toHaveText('postgres://fleet:***@10.9.1.5/fleet');
    await expect(detail.locator('[data-pair-side="main"] [data-pair-refused]')).toHaveText(
      '가려진 비밀번호(***)로는 저장할 수 없습니다. 비밀번호를 입력하세요',
    );
    await expect(detail.locator('[data-pair-side="backup"] [data-pair-refused]')).toHaveCount(0);
    // Typing the password in a new edit saves, and the refusal goes.
    await detail.getByRole('button', { name: '편집' }).click();
    await mainDb.fill('postgres://fleet:fourth@10.9.1.4/fleet');
    await page.getByRole('button', { name: '저장' }).click();
    await expect(shown('main')).toHaveText('postgres://fleet:***@10.9.1.4/fleet');
    await expect(shown('backup')).toHaveText('postgres://fleet:***@10.9.1.2/fleet');
    await expect(detail.locator('[data-pair-refused]')).toHaveCount(0);

    // A save with nothing changed writes nothing and leaves the edit.
    await detail.getByRole('button', { name: '편집' }).click();
    let puts = 0;
    page.on('request', (r) => {
      if (r.method() === 'PUT' && r.url().includes('/databases')) puts += 1;
    });
    await page.getByRole('button', { name: '저장' }).click();
    await expect(page.getByLabel('메인 DB 주소')).toHaveCount(0);
    expect(puts).toBe(0);
  } finally {
    await leftovers();
  }
});

test('a save the server finds changed since it read the pair ends the edit, reads the pair again and says why on the field', async ({
  page,
  request,
}) => {
  const name = 'e2e-pair-changed';
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const leftovers = async () => {
    const list = (await (await request.get('/api/v1/fleet-pairs', auth)).json()) as { id: string; name: string }[];
    for (const p of list.filter((p) => p.name === name)) {
      await request.delete(`/api/v1/fleet-pairs/${p.id}`, auth);
    }
  };
  await leftovers();

  try {
    const created = await request.post('/api/v1/fleet-pairs', {
      ...auth,
      data: { name, main_host: 'e2e-changed-a', backup_host: 'e2e-changed-b' },
    });
    expect(created.status()).toBe(201);
    const id = ((await created.json()) as { id: string }).id;
    const setDatabases = async (data: Record<string, unknown>) =>
      expect((await request.put(`/api/v1/fleet-pairs/${id}/databases`, { ...auth, data })).status()).toBe(200);
    await setDatabases({ main: { url: 'postgres://fleet:one@10.9.4.1/fleet' } });

    await page.goto('/fleet-pairs');
    await page.getByRole('row').filter({ hasText: name }).click();
    const detail = page.locator('[data-fleet-pair-detail]');
    await detail.getByRole('button', { name: '편집' }).click();
    const mainDb = page.getByLabel('메인 DB 주소');
    await mainDb.fill('postgres://fleet:***@10.9.4.9/fleet');

    // Both hosts change elsewhere while the edit is open, and the server answers the save that its
    // host's setting changed after it read it.
    await setDatabases({
      main: { url: 'postgres://fleet:two@10.9.4.2/fleet' },
      backup: { url: 'postgres://fleet:three@10.9.4.3/fleet' },
    });
    await page.route(`**/api/v1/fleet-pairs/${id}/databases`, (route) =>
      route.fulfill({
        status: 409,
        contentType: 'application/json',
        body: JSON.stringify({ error: 'conflict', message: 'the setting changed since it was read; load it again' }),
      }),
    );
    await page.getByRole('button', { name: '저장' }).click();

    // The edit ends and both fields show what is stored now; the refused one says it changed
    // meanwhile, and the refusal is not a failed request.
    const shown = (side: 'main' | 'backup') => detail.locator(`[data-pair-side="${side}"] [data-pair-db]`);
    const refusal = (side: 'main' | 'backup') => detail.locator(`[data-pair-side="${side}"] [data-pair-refused]`);
    await expect(mainDb).toHaveCount(0);
    await expect(shown('main')).toHaveText('postgres://fleet:***@10.9.4.2/fleet');
    await expect(shown('backup')).toHaveText('postgres://fleet:***@10.9.4.3/fleet');
    await expect(refusal('main')).toHaveText('그사이 다른 곳에서 이 설정이 바뀌었습니다. 확인하고 다시 저장하세요');
    await expect(refusal('backup')).toHaveCount(0);
    await expect(page.getByText('요청이 실패했습니다', { exact: false })).toHaveCount(0);
  } finally {
    await leftovers();
  }
});

test("a save answered after another pair's edit began leaves that edit as it is", async ({ page, request }) => {
  const [nameA, nameB] = ['e2e-pair-left-a', 'e2e-pair-left-b'];
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const leftovers = async () => {
    const list = (await (await request.get('/api/v1/fleet-pairs', auth)).json()) as { id: string; name: string }[];
    for (const p of list.filter((p) => p.name === nameA || p.name === nameB)) {
      await request.delete(`/api/v1/fleet-pairs/${p.id}`, auth);
    }
  };
  type Stored = { name: string; main_db: { url: string } | null; backup_db: { url: string } | null };
  const stored = async (name: string) =>
    ((await (await request.get('/api/v1/fleet-pairs', auth)).json()) as Stored[]).find((p) => p.name === name);
  const create = async (name: string, hosts: [string, string], main: string) => {
    const created = await request.post('/api/v1/fleet-pairs', {
      ...auth,
      data: { name, main_host: hosts[0], backup_host: hosts[1] },
    });
    expect(created.status()).toBe(201);
    const id = ((await created.json()) as { id: string }).id;
    const put = await request.put(`/api/v1/fleet-pairs/${id}/databases`, { ...auth, data: { main: { url: main } } });
    expect(put.status()).toBe(200);
    return id;
  };
  await leftovers();

  try {
    const idA = await create(nameA, ['e2e-left-a1', 'e2e-left-a2'], 'postgres://fleet:asecret@10.9.2.1/fleet');
    const idB = await create(nameB, ['e2e-left-b1', 'e2e-left-b2'], 'postgres://fleet:bsecret@10.9.3.1/fleet');

    // The next request `hold` matches waits until `release` lets every held one through.
    let hold: ((method: string, path: string) => boolean) | null = null;
    const held: Array<() => void> = [];
    const release = () => held.splice(0).forEach((go) => go());
    await page.route('**/api/v1/fleet-pairs**', async (route) => {
      const r = route.request();
      if (hold?.(r.method(), new URL(r.url()).pathname)) {
        hold = null;
        await new Promise<void>((resolve) => held.push(resolve));
      }
      await route.continue();
    });

    await page.goto('/fleet-pairs');
    const detail = page.locator('[data-fleet-pair-detail]');
    const row = (name: string) => page.getByRole('row').filter({ hasText: name });
    const mainDb = page.getByLabel('메인 DB 주소');
    const backupDb = page.getByLabel('백업 DB 주소');
    const openEdit = async (name: string) => {
      await row(name).click();
      await expect(detail).toContainText(name);
      await detail.getByRole('button', { name: '편집' }).click();
    };

    // A's masked new address is refused, and the save is held while B's edit opens: the refusal
    // leaves B's edit as it is and says A's refusal by name.
    await openEdit(nameA);
    await mainDb.fill('postgres://fleet:***@10.9.2.9/fleet');
    hold = (method) => method === 'PUT';
    const refused = page.waitForResponse((r) => r.request().method() === 'PUT');
    await page.getByRole('button', { name: '저장' }).click();
    await expect.poll(() => hold).toBeNull();
    await openEdit(nameB);
    await backupDb.fill('postgres://fleet:bnew@10.9.3.2/fleet');
    release();
    expect((await refused).status()).toBe(422);
    await expect(page.getByText(`「${nameA}」 짝의 DB 저장이 거절되었습니다`, { exact: false })).toBeVisible();
    await expect(mainDb).toHaveValue('postgres://fleet:***@10.9.3.1/fleet');
    await expect(backupDb).toHaveValue('postgres://fleet:bnew@10.9.3.2/fleet');
    await expect(detail.getByText('가려진 비밀번호(***)로는 저장할 수 없습니다', { exact: false })).toHaveCount(0);

    // B's save sends B's change only.
    const sent = page.waitForRequest((r) => r.method() === 'PUT' && r.url().includes(`/fleet-pairs/${idB}/databases`));
    await page.getByRole('button', { name: '저장' }).click();
    expect((await sent).postDataJSON()).toEqual({ backup: { url: 'postgres://fleet:bnew@10.9.3.2/fleet' } });
    await expect(backupDb).toHaveCount(0);
    expect((await stored(nameA))?.main_db?.url).toBe('postgres://fleet:***@10.9.2.1/fleet');
    expect((await stored(nameB))?.main_db?.url).toBe('postgres://fleet:***@10.9.3.1/fleet');

    // A save that succeeds after B's edit began leaves B's edit open, and B's footer is not held as
    // saving A.
    await openEdit(nameA);
    await backupDb.fill('postgres://fleet:anew@10.9.2.2/fleet');
    hold = (method) => method === 'PUT';
    const saved = page.waitForResponse((r) => r.request().method() === 'PUT');
    await page.getByRole('button', { name: '저장' }).click();
    await expect.poll(() => hold).toBeNull();
    await openEdit(nameB);
    await expect(page.getByRole('button', { name: '저장' })).toBeEnabled();
    await mainDb.fill('postgres://fleet:bthird@10.9.3.3/fleet');
    release();
    expect((await saved).status()).toBe(200);
    // A shows what its save stored, so the answer has landed before B is looked at again.
    await row(nameA).click();
    await expect(detail.locator('[data-pair-side="backup"] [data-pair-db]')).toHaveText(
      'postgres://fleet:***@10.9.2.2/fleet',
    );
    await row(nameB).click();
    await expect(detail).toContainText(nameB);
    await expect(mainDb).toHaveValue('postgres://fleet:bthird@10.9.3.3/fleet');
    await page.getByRole('button', { name: '취소' }).click();
    expect((await stored(nameA))?.backup_db?.url).toBe('postgres://fleet:***@10.9.2.2/fleet');

    // While A's save is on its way, A's edit cannot be opened again (its late answer would end it):
    // the edit button stays, locked with the reason, until the answer lands.
    await openEdit(nameA);
    await backupDb.fill('postgres://fleet:afourth@10.9.2.4/fleet');
    hold = (method) => method === 'PUT';
    const late = page.waitForResponse((r) => r.request().method() === 'PUT');
    await page.getByRole('button', { name: '저장' }).click();
    await expect.poll(() => hold).toBeNull();
    await openEdit(nameB);
    await page.getByRole('button', { name: '취소' }).click();
    await row(nameA).click();
    await expect(detail).toContainText(nameA);
    await expect(page.getByTestId('detail-edit-locked')).toBeVisible();
    await expect(page.getByTestId('detail-edit')).toHaveCount(0);
    release();
    expect((await late).status()).toBe(200);
    await expect(page.getByTestId('detail-edit')).toBeEnabled();

    // Two saves on their way at once: B's save does not free A's edit while A's answer is still out.
    const putOf = (id: string) => (r: { request: () => { method: () => string }; url: () => string }) =>
      r.request().method() === 'PUT' && r.url().includes(`/fleet-pairs/${id}/databases`);
    // A is still the pair in view, and a row click toggles: edit it in place.
    await detail.getByRole('button', { name: '편집' }).click();
    await backupDb.fill('postgres://fleet:afifth@10.9.2.5/fleet');
    hold = (method) => method === 'PUT';
    const answerA = page.waitForResponse(putOf(idA));
    await page.getByRole('button', { name: '저장' }).click();
    await expect.poll(() => hold).toBeNull();
    await openEdit(nameB);
    await mainDb.fill('postgres://fleet:bfifth@10.9.3.5/fleet');
    hold = (method) => method === 'PUT';
    const answerB = page.waitForResponse(putOf(idB));
    await page.getByRole('button', { name: '저장' }).click();
    await expect.poll(() => hold).toBeNull();
    await row(nameA).click();
    await expect(detail).toContainText(nameA);
    await expect(page.getByTestId('detail-edit-locked')).toBeVisible();
    await expect(page.getByTestId('detail-edit')).toHaveCount(0);
    release();
    expect((await answerA).status()).toBe(200);
    expect((await answerB).status()).toBe(200);
    await expect(page.getByTestId('detail-edit')).toBeEnabled();
  } finally {
    await leftovers();
  }
});

const MAIN = '00000000-0000-4000-8000-0000000000c1';
const BACKUP = '00000000-0000-4000-8000-0000000000c2';
const LINE = '00000000-0000-4000-8000-0000000000d1';
const ON = { ha: 'builtin', ha_db: 'shared', lease_ttl_secs: 10 };
const ALONE = { ha: 'off', ha_db: null, lease_ttl_secs: null };

/**
 * One pair with its two installs, its fleets' own `/status` and the writes asked of them, all held here.
 * A side whose `runs` is null does not answer.
 */
async function pairWorld(page: Page, over: Record<string, unknown> = {}) {
  const world = {
    row: pair({
      name: '1층 관제',
      main_install_id: MAIN,
      backup_install_id: BACKUP,
      used_by: [{ id: LINE, name: '라인 A' }],
      ...over,
    }) as Record<string, unknown>,
    runs: {
      main: { phase: 'serving', pair_settings: ALONE } as object | null,
      backup: { phase: 'serving', pair_settings: ALONE } as object | null,
    },
    state: { [MAIN]: 'Running', [BACKUP]: 'Running' } as Record<string, string>,
    /** Installs their host starts on its own after a boot. */
    onBoot: [] as string[],
    saved: [] as unknown[],
    controls: [] as string[],
  };
  const json = (body: unknown, status = 200) => ({ status, contentType: 'application/json', body: JSON.stringify(body) });
  const cors = {
    'access-control-allow-origin': '*',
    'access-control-allow-headers': 'authorization, content-type',
    'access-control-allow-methods': 'GET, OPTIONS',
  };
  await page.route('**/api/v1/fleet-pairs', (route) => route.fulfill(json([world.row])));
  await page.route('**/api/v1/fleet-pairs/*', (route) => route.fulfill(json(world.row)));
  await page.route('**/api/v1/fleet-pairs/*/settings', (route) => {
    const settings = route.request().postDataJSON() as unknown;
    world.saved.push(settings);
    world.row = { ...world.row, settings, main_awaits_install: true, backup_awaits_install: true };
    return route.fulfill(json(world.row));
  });
  await page.route(`**/api/v1/solutions/${LINE}/fleet-console`, (route) =>
    route.fulfill(json({ urls: ['ws://fleet-1a.test:8081/ws', 'ws://fleet-1b.test:8081/ws'] })),
  );
  for (const [host, side] of [['fleet-1a', 'main'], ['fleet-1b', 'backup']] as const) {
    await page.route(`http://${host}.test:8081/status`, (route) => {
      if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: cors });
      const answer = world.runs[side];
      return answer ? route.fulfill({ ...json(answer), headers: cors }) : route.abort('connectionrefused');
    });
  }
  await page.route('**/api/v1/sw-instances/*', (route) => {
    const id = new URL(route.request().url()).pathname.split('/').pop()!;
    if (!(id in world.state)) return route.fallback();
    const autostart = { enabled: world.onBoot.includes(id), start_delay_secs: 0, start_order: 0, after_agent_restart: false };
    return route.fulfill(
      json({ id, state: world.state[id], host_name: id === MAIN ? 'fleet-1a' : 'fleet-1b', package_id: 'pkg', autostart }),
    );
  });
  await page.route('**/api/v1/sw-instances/*/control', (route) => {
    const id = new URL(route.request().url()).pathname.split('/').at(-2)!;
    world.controls.push(`${(route.request().postDataJSON() as { verb: string }).verb} ${id}`);
    world.state[id] = 'Stopped';
    world.runs[id === MAIN ? 'main' : 'backup'] = null;
    return route.fulfill(json({ id, state: 'Stopped' }));
  });
  await page.goto('/fleet-pairs');
  await page.getByRole('row').filter({ hasText: '1층 관제' }).click();
  return world;
}

test('failover settings - saved beside what each fleet runs on, and turning it on names the order and its risk', async ({ page }) => {
  const world = await pairWorld(page);
  const detail = page.locator('[data-fleet-pair-detail]');
  const cell = (row: string, side: 'main' | 'backup') =>
    detail.locator(`[data-pair-setting="${row}"] [data-pair-setting-runs="${side}"]`);

  // Two fleets that each run alone answer as active: said before anything else.
  await expect(detail.locator('[data-pair-both-active]')).toContainText('둘이 함께 로봇을 몰 수 있습니다');
  await expect(cell('ha', 'main')).toHaveText('끔');
  world.runs.backup = null;
  await expect(cell('ha', 'backup')).toHaveText('모름', { timeout: 15_000 });
  await expect(detail).toContainText('저장한 적이 없어');

  // Nothing is chosen for a pair never saved, and a save without a choice writes nothing.
  await detail.getByRole('button', { name: '편집' }).click();
  await expect(detail.locator('[data-pair-settings-later]')).toContainText('설치할 때 적용됩니다');
  await expect(page.getByRole('textbox', { name: '넘겨받기까지의 시간' })).toHaveCount(0);
  await page.getByRole('combobox', { name: '자동 전환' }).click();
  await page.getByRole('option', { name: '관제가 스스로' }).click();
  const lease = page.getByRole('textbox', { name: '넘겨받기까지의 시간' });
  await expect(lease).toHaveValue('10');
  await lease.fill('3');
  await page.getByRole('button', { name: '저장' }).click();
  await expect(detail.getByRole('alert')).toContainText('5초에서 300초 사이');
  expect(world.saved).toEqual([]);
  await lease.fill('10');
  await page.getByRole('button', { name: '저장' }).click();
  await expect(lease).toHaveCount(0);
  expect(world.saved).toEqual([ON]);

  // Saved is not applied: the values differ and one order stands, its risk said before it is begun.
  const rollout = detail.locator('[data-pair-rollout]');
  await expect(rollout).toHaveAttribute('data-pair-rollout', 'stopBoth');
  await expect(rollout.locator('[data-pair-rollout-risk]')).toContainText('백업이 넘겨받지 않으며');
  await expect(cell('ha', 'main').locator('[data-pair-differs]')).toBeVisible();
  await expect(cell('lease', 'main').locator('[data-pair-differs]')).toHaveCount(0);
  await expect(rollout.locator('[data-pair-step]')).toHaveText([/두 관제 정지: fleet-1b, fleet-1a/, /fleet-1a에 관제 설치/, /fleet-1b에 관제 설치/]);
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/pair-rollout.png` });

  // Each stop is asked about, and the step is done once both are stopped.
  for (const [host, id] of [['fleet-1b', BACKUP], ['fleet-1a', MAIN]]) {
    await rollout.getByRole('button', { name: `${host} 정지` }).click();
    const question = page.getByRole('dialog');
    await expect(question).toContainText('로봇이 멈춥니다');
    if (id === BACKUP) {
      await question.getByRole('button', { name: '취소' }).click();
      expect(world.controls).toEqual([]);
      await rollout.getByRole('button', { name: `${host} 정지` }).click();
    }
    await question.getByRole('button', { name: '정지', exact: true }).click();
    await expect(question).toHaveCount(0);
  }
  expect(world.controls).toEqual([`Stop ${BACKUP}`, `Stop ${MAIN}`]);
  await expect(rollout.locator('[data-pair-step="stop"]')).toHaveAttribute('data-done', 'true', { timeout: 15_000 });

  // Installed on both and running on it: only then is it said to be applied.
  world.row = { ...world.row, main_awaits_install: false, main_sent: ON };
  world.runs.main = { phase: 'serving', pair_settings: ON };
  await expect(rollout.locator('[data-pair-step="install"]').first()).toHaveAttribute('data-done', 'true', { timeout: 15_000 });
  world.row = { ...world.row, backup_awaits_install: false, backup_sent: ON };
  await expect(rollout).toHaveCount(0, { timeout: 15_000 });
  await expect(detail.locator('[data-pair-untold]')).toBeVisible();
  world.runs.backup = { phase: 'standby', pair_settings: ON };
  await expect(detail.locator('[data-pair-applied]')).toBeVisible({ timeout: 15_000 });
  await expect(detail.locator('[data-pair-side="main"] [data-pair-role]')).toHaveText('활성');
  await expect(detail.locator('[data-pair-side="backup"] [data-pair-role]')).toHaveText('대기');
});

test('failover settings - turning it off stops the standby, and a fleet that dropped the settings is named', async ({ page }) => {
  const world = await pairWorld(page, { settings: { ...ON, ha: 'off' }, main_awaits_install: true, backup_awaits_install: true });
  world.runs.main = { phase: 'standby', pair_settings: ON };
  world.runs.backup = { phase: 'serving', pair_settings: ON };
  const detail = page.locator('[data-fleet-pair-detail]');
  const rollout = detail.locator('[data-pair-rollout="turnOff"]');
  await expect(rollout.locator('[data-pair-step]')).toHaveText(
    [/대기 관제 정지: fleet-1a/, /fleet-1b에 관제 설치/, /fleet-1a의 관제는 정지한 채로 두기/],
    { timeout: 15_000 },
  );
  await expect(rollout.locator('[data-pair-rollout-risk]')).toContainText('넘겨받을 쪽이 없습니다');
  // The step's way goes to that install on the software screen.
  await expect(rollout.getByRole('link', { name: '설치 화면' })).toHaveAttribute('href', '/master/sw-packages');

  // An agent too old installs without passing the settings on: the install counts as sent, the fleet runs on.
  world.row = { ...world.row, settings: ON, main_awaits_install: false, backup_awaits_install: false, main_sent: ON, backup_sent: ON };
  world.runs.main = { phase: 'standby', pair_settings: { ...ON, lease_ttl_secs: 30 } };
  const ignored = detail.locator('[data-pair-ignored]');
  await expect(ignored).toContainText('fleet-1a의 관제가 저장한 값과 다르게 돕니다', { timeout: 15_000 });
  await expect(ignored).toContainText('관제를 다시 설치하세요. 그래도 다르면');
  await expect(rollout).toHaveCount(0);

  // Only the lease length changed: nothing has to stop. On a database each, the pair does not fail over
  // meanwhile, and that is said; on a shared one it does.
  const inTurn = detail.locator('[data-pair-rollout="inTurn"]');
  const each = { ...ON, ha_db: 'replicated' };
  world.runs.main = { phase: 'standby', pair_settings: each };
  world.runs.backup = { phase: 'serving', pair_settings: each };
  world.row = { ...world.row, settings: { ...each, lease_ttl_secs: 20 }, main_awaits_install: true, backup_awaits_install: true };
  await expect(inTurn.locator('[data-pair-step]')).toHaveText([/fleet-1a에 관제 설치/, /fleet-1b에 관제 설치/], { timeout: 15_000 });
  await expect(inTurn.locator('[data-pair-rollout-risk]')).toContainText('백업이 넘겨받지 않으며');
  world.runs.main = { phase: 'standby', pair_settings: ON };
  world.runs.backup = { phase: 'serving', pair_settings: ON };
  world.row = { ...world.row, settings: { ...ON, lease_ttl_secs: 20 } };
  await expect(inTurn.locator('[data-pair-rollout-risk]')).toHaveCount(0, { timeout: 15_000 });
  await expect(inTurn).toBeVisible();
});

test('failover settings - a host whose agent does not answer is asked no stop, and says what to do first', async ({ page }) => {
  const world = await pairWorld(page, { settings: { ...ON, ha: 'off' }, main_awaits_install: true, backup_awaits_install: true });
  world.runs.main = { phase: 'serving', pair_settings: ON };
  world.runs.backup = null;
  world.state[BACKUP] = 'Unreachable';
  const rollout = page.locator('[data-fleet-pair-detail] [data-pair-rollout="turnOff"]');
  const stop = rollout.locator('[data-pair-step="stopStandby"]');
  await expect(stop).toContainText('fleet-1b의 에이전트가 답하지 않습니다', { timeout: 15_000 });
  await expect(stop.getByRole('button')).toHaveCount(0);
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/pair-unreached.png` });

  // It answers again, with its fleet running: now there is something to stop.
  world.state[BACKUP] = 'Running';
  await expect(stop.getByRole('button', { name: 'fleet-1b 정지' })).toBeVisible({ timeout: 15_000 });
  await expect(stop).not.toContainText('답하지 않습니다');
});

test('failover settings - turned off after the main host was lost, the order goes on with the fleet left, as its own screen says', async ({ page }) => {
  const world = await pairWorld(page, {
    settings: { ...ON, ha: 'off' },
    main_sent: ON,
    backup_sent: ON,
    main_awaits_install: true,
    backup_awaits_install: true,
    held: false,
    holder_host: 'fleet-1a',
  });
  world.runs.main = null;
  world.runs.backup = { phase: 'standby_manual', pair_settings: ON };
  world.state[MAIN] = 'Unreachable';
  const rollout = page.locator('[data-fleet-pair-detail] [data-pair-rollout="goOnAlone"]');
  await expect(rollout.locator('[data-pair-rollout-risk]')).toContainText('fleet-1a의 호스트를 살릴 수 있으면 먼저 살리세요', { timeout: 15_000 });
  await expect(rollout.locator('[data-pair-step]')).toHaveText([/^1\. fleet-1b의 관제 정지/, /^2\. fleet-1b의 관제를 다시 기동하고, fleet-1a의 관제가 멈춘 것을 확인/]);
  // Nothing is asked of the lost host.
  await expect(rollout.locator('[data-pair-step="install"]')).toHaveCount(0);
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/pair-alone.png` });

  await rollout.getByRole('button', { name: 'fleet-1b 정지' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '정지', exact: true }).click();
  await expect(rollout.locator('[data-pair-step="stopLeft"]')).toHaveAttribute('data-done', 'true', { timeout: 15_000 });
  await expect(rollout.locator('[data-pair-step="startLeft"]').getByRole('link')).toHaveAttribute('href', /sw-packages/);

  // The main's host answers again: the order is the usual one, with both hosts in reach.
  world.state[MAIN] = 'Running';
  world.runs.main = { phase: 'serving', pair_settings: ON };
  await expect(page.locator('[data-pair-rollout="turnOff"]')).toBeVisible({ timeout: 15_000 });
});

test('failover settings - turned off, a running fleet off autostart beside a stopped one on it is told to leave none after an outage', async ({ page }) => {
  const world = await pairWorld(page, {
    settings: { ...ON, ha: 'off' },
    main_awaits_install: false,
    main_sent: { ...ON, ha: 'off' },
    backup_awaits_install: true,
  });
  world.runs.backup = null;
  world.state[BACKUP] = 'Stopped';
  world.onBoot = [BACKUP];
  const detail = page.locator('[data-fleet-pair-detail]');
  const warns = detail.locator('[data-pair-none-after-outage]');
  await expect(warns).toContainText('아무 관제도 뜨지 않습니다', { timeout: 15_000 });
  await expect(warns).toContainText('fleet-1a의 자동 시작도 켜세요');
  await expect(warns.getByRole('link')).toHaveAttribute('href', '/master/sw-packages');
  await expect(detail.locator('[data-pair-applied]')).toBeVisible();
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/pair-outage.png` });
  // Both on autostart: the one that ran last comes up, and the other waits for a person.
  world.onBoot = [MAIN, BACKUP];
  await expect(warns).toHaveCount(0, { timeout: 15_000 });
  await expect(detail.locator('[data-pair-applied]')).not.toContainText('자동 시작');
});

test('failover settings - turned off, a backup a person started is not told to be installed, but how to get failover back', async ({ page }) => {
  const each = { ...ON, ha_db: 'replicated' };
  const world = await pairWorld(page, {
    settings: { ...each, ha: 'off' },
    main_awaits_install: false,
    main_sent: { ...each, ha: 'off' },
    backup_awaits_install: true,
    backup_sent: each,
    held: true,
    holder_host: 'fleet-1b',
    alone_install_id: BACKUP,
  });
  world.runs.main = null;
  world.state[MAIN] = 'Stopped';
  world.runs.backup = { phase: 'serving', pair_settings: each };
  const detail = page.locator('[data-fleet-pair-detail]');
  const told = detail.locator('[data-pair-started-in-place]');
  await expect(told).toContainText('fleet-1b의 관제가 fleet-1a 대신 몰고 있습니다', { timeout: 15_000 });
  await expect(told).toContainText('fleet-1a에 관제를 설치하세요');
  await expect(detail.locator('[data-pair-rollout]')).toHaveCount(0);
  // An install there is refused until failover is saved as on, so nothing leads to it yet.
  await expect(told.getByRole('link')).toHaveCount(0);
  await expect(told.getByRole('button')).toHaveCount(0);
  const outage = detail.locator('[data-pair-none-after-outage]');
  await expect(outage).toHaveCount(0);
  world.onBoot = [MAIN];
  await expect(outage).toContainText('아무 관제도 뜨지 않습니다', { timeout: 15_000 });
  await expect(told).toBeVisible();
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/pair-in-place.png` });

  // Once it was installed with failover off as well, both have to stop for the way back.
  world.row = { ...world.row, backup_awaits_install: false, backup_sent: { ...each, ha: 'off' } };
  await expect(told).toContainText('두 관제를 정지한 뒤 fleet-1b, fleet-1a 순서로', { timeout: 15_000 });
  await expect(told).not.toContainText('멈추지 않습니다');
  world.row = { ...world.row, backup_awaits_install: true, backup_sent: each };

  // Turned on again, only the other host is left to do.
  world.row = { ...world.row, settings: each, main_awaits_install: true, backup_awaits_install: false, alone_install_id: null };
  const back = detail.locator('[data-pair-rollout="stopBoth"]');
  await expect(back.locator('[data-pair-step][data-done="false"]')).toHaveText([/fleet-1a에 관제 설치/], { timeout: 15_000 });
});

test('failover settings - turning it off with a database each says what that leaves of the backup', async ({ page }) => {
  const each = { ...ON, ha_db: 'replicated' };
  const world = await pairWorld(page, { settings: each, main_awaits_install: false, main_sent: each, backup_sent: null });
  const detail = page.locator('[data-fleet-pair-detail]');
  const notes = detail.locator('[data-pair-off-notes]');
  await detail.getByRole('button', { name: '편집' }).click();
  await expect(notes).toHaveCount(0);
  await page.getByRole('combobox', { name: '자동 전환' }).click();
  await page.getByRole('option', { name: '끔', exact: true }).click();
  await expect(notes).toContainText('백업 호스트를 아주 치우려면');
  await expect(notes).toContainText('버전을 올릴 때는 자동 전환을 켜서 저장하고');
  await expect(notes.locator('[data-pair-off-never-on]')).toContainText('백업을 사람이 켤 수 없습니다');
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/pair-off-notes.png` });
  await detail.getByRole('button', { name: '취소' }).click();

  // Both were installed with failover on: the backup can be started.
  world.row = { ...world.row, backup_awaits_install: false, backup_sent: each };
  await expect(detail.locator('[data-pair-rollout]')).toHaveCount(0, { timeout: 15_000 });
  await detail.getByRole('button', { name: '편집' }).click();
  await page.getByRole('combobox', { name: '자동 전환' }).click();
  await page.getByRole('option', { name: '끔', exact: true }).click();
  await expect(notes).toBeVisible();
  await expect(notes.locator('[data-pair-off-never-on]')).toHaveCount(0);
});

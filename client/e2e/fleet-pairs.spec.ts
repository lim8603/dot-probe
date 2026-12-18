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
  await expect(page.getByRole('heading', { name: '관제 짝', exact: true })).toBeVisible();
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

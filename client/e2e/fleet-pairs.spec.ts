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

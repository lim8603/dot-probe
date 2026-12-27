import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { apiToken } from './helpers';

/**
 * The session against a real Solution when the access token has expired. The server refuses the
 * stale token itself; only the refresh request is cut off or sent with a broken token.
 */

const REFRESH = '**/api/v1/auth/refresh';

/**
 * Replaces parts of the saved session, which the next page load restores. To be called once the page
 * has read something: a whole run outlasts the token it starts with, and the page's own refresh would
 * save a good session over the spoiled one.
 */
async function spoilSession(page: Page, spoiled: Record<string, string>): Promise<void> {
  await page.evaluate((parts) => {
    const saved = JSON.parse(localStorage.getItem('probe.auth') ?? '{}') as object;
    localStorage.setItem('probe.auth', JSON.stringify({ ...saved, ...parts }));
  }, spoiled);
}

const savedToken = (page: Page) =>
  page.evaluate(() => (JSON.parse(localStorage.getItem('probe.auth') ?? '{}') as { token?: string }).token);

test('a refresh nothing answers keeps the session, and the next try renews it', async ({ page }) => {
  await page.goto('/master/users');
  await expect(page.getByRole('gridcell', { name: 'admin', exact: true }).first()).toBeVisible();
  await spoilSession(page, { token: 'expired' });

  let asked = 0;
  await page.route(REFRESH, (route) => {
    asked += 1;
    return route.abort('connectionrefused');
  });
  await page.reload();
  const failed = page.getByTestId('crud-list-failed');
  await expect(failed).toContainText('Failed to fetch');
  // A list that could not be read is not shown as an empty one.
  await expect(page.getByText('아직 등록된 항목이 없습니다')).toHaveCount(0);
  expect(asked).toBeGreaterThan(0);
  await expect(page).toHaveURL(/\/master\/users$/);
  expect(await savedToken(page)).toBe('expired');

  // The server is back: the screen's own retry is enough.
  await page.unroute(REFRESH);
  await failed.getByRole('button').click();
  await expect(failed).toHaveCount(0);
  await expect(page.getByRole('gridcell', { name: 'admin', exact: true }).first()).toBeVisible();
  expect(await savedToken(page)).not.toBe('expired');
});

test('a refresh the server refuses ends the session', async ({ page }) => {
  await page.goto('/master/users');
  await expect(page.getByRole('gridcell', { name: 'admin', exact: true }).first()).toBeVisible();
  await spoilSession(page, { token: 'expired', refreshToken: 'broken' });

  await page.reload();
  await page.waitForURL('**/login');
  expect(await savedToken(page)).toBeUndefined();
});

test('a locked account reads why it cannot sign in', async ({ browser, request, cleanup }) => {
  const username = 'e2e-locked-login';
  const password = 'e2e-locked-login-pw-1';
  cleanup.track('users', username);
  await cleanup.reclaim();
  const token = await apiToken(request);
  const created = await request.post('/api/v1/users', {
    headers: { Authorization: `Bearer ${token}` },
    data: { username, password, role: 'Operator' },
  });
  expect(created.status(), await created.text()).toBe(201);

  const context = await browser.newContext({ storageState: { cookies: [], origins: [] } });
  const page = await context.newPage();
  try {
    await page.goto('/login');
    const signIn = async (secret: string) => {
      await page.getByLabel('아이디').fill(username);
      await page.getByLabel('비밀번호', { exact: true }).fill(secret);
      await page.getByRole('button', { name: '로그인', exact: true }).click();
    };
    const said = page.getByRole('alert');
    await signIn('wrong');
    await expect(said).toHaveText('아이디 또는 비밀번호가 맞지 않습니다');
    // The rest of the allowed failures go through the API; the last one locks the account.
    await expect
      .poll(async () => (await request.post('/api/v1/auth/login', { data: { username, password: 'wrong' } })).status())
      .toBe(423);
    // The right password is refused as well, and the page says the account is locked.
    await signIn(password);
    await expect(said).toContainText('계정이 잠겼습니다');
  } finally {
    await context.close();
  }
});

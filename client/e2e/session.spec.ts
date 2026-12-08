import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';

/**
 * The session against a real Solution when the access token has expired. The server refuses the
 * stale token itself; only the refresh request is cut off or sent with a broken token.
 */

const REFRESH = '**/api/v1/auth/refresh';

/** Replaces parts of the saved session, which the next page load restores. */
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
  await spoilSession(page, { token: 'expired', refreshToken: 'broken' });

  await page.reload();
  await page.waitForURL('**/login');
  expect(await savedToken(page)).toBeUndefined();
});

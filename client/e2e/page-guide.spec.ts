import { expect, test } from './fixtures';

/**
 * Page guide "?" button and right drawer.
 *
 * 1. Software page: an unread notice puts a dot on "?" → opening shows the notice as the top
 *    section → after closing, the dot stays gone across a reload (localStorage).
 * 2. Robots page: no notice, so no dot → opening shows the readme section, and the instance
 *    caption moved out of the page body is not in the body.
 * 3. Settings page: the same spot opens the same drawer.
 */

test('software: unread notice dot, drawer, the dot is gone once read', async ({ page }) => {
  await page.goto('/master/sw-packages');
  await page.evaluate(() => localStorage.removeItem('probe.pageGuideSeen'));
  await page.reload();

  const guide = page.getByRole('button', { name: '페이지 안내' });
  await expect(guide).toBeVisible();
  await expect(page.getByTestId('page-guide-unread')).toBeVisible();

  await guide.click();
  const body = page.getByTestId('page-guide-body');
  await expect(body.getByText('세 층')).toBeVisible();
  await expect(body.getByText('공지').first()).toBeVisible();
  // Close with Escape: on this page the notification toast's close button (z-index above the
  // drawer) floats over the drawer header's close button and intercepts the click.
  await expect(page.getByTestId('page-guide-drawer').getByRole('button', { name: '닫기' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(body).toBeHidden();
  await expect(page.getByTestId('page-guide-unread')).toHaveCount(0);

  await page.reload();
  await expect(page.getByRole('button', { name: '페이지 안내' })).toBeVisible();
  await expect(page.getByTestId('page-guide-unread')).toHaveCount(0);
});

test('robots: a page without notices has no dot, and the caption is in the drawer, not the body', async ({ page }) => {
  await page.goto('/master/robots');
  await expect(page.getByRole('button', { name: '페이지 안내' })).toBeVisible();
  await expect(page.getByTestId('page-guide-unread')).toHaveCount(0);
  await expect(page.getByText('실물 로봇 개체를 등록합니다', { exact: false })).toHaveCount(0);

  await page.getByRole('button', { name: '페이지 안내' }).click();
  const body = page.getByTestId('page-guide-body');
  await expect(body.getByText('모델과 개체')).toBeVisible();
  await expect(body.getByText('적재 자리')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(body).toBeHidden();
});

test('settings: the ? in the same spot right of the title opens the same drawer', async ({ page }) => {
  await page.goto('/settings');
  await expect(page.getByRole('heading', { name: '시스템 설정', exact: true })).toBeVisible();
  await page.getByRole('button', { name: '페이지 안내' }).click();
  const body = page.getByTestId('page-guide-body');
  await expect(body.getByText('무엇을 정하나')).toBeVisible();
  await expect(body.getByText('관제 보관 값과 다르다')).toBeVisible();
});

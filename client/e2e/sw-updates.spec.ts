import type { Page, Route } from '@playwright/test';
import { expect, test } from './fixtures';

/**
 * Software screen, updates tab: a person settles a software update the fleet held a robot for.
 *
 * Rows are written only by the fleet's readiness signal and the install worker, so the list and
 * the two actions are intercepted rather than seeded. Runs in the inherited Administrator session:
 * installing again and giving up are Administrator and above (`require_sw_install`).
 */

const FAILED = {
  id: '6a0d5c7e-0000-4000-8000-000000000001',
  robot_serial: 'AMR-7',
  robot_instance_id: '6a0d5c7e-0000-4000-8000-0000000000aa',
  release_id: '6a0d5c7e-0000-4000-8000-0000000000bb',
  package_name: 'robot-runtime',
  release_version: '2.4.0',
  status: 'failed',
  failure_reason: 'the host agent did not answer',
  signaled_at: '2026-10-03T09:00:00Z',
  attempted_at: '2026-10-03T09:00:05Z',
  completed_at: '2026-10-03T09:00:20Z',
  fleet_reported_at: '2026-10-03T09:00:21Z',
};

const INSTALLING = {
  ...FAILED,
  id: '6a0d5c7e-0000-4000-8000-000000000002',
  robot_serial: 'AMR-8',
  status: 'installing',
  failure_reason: null,
  completed_at: null,
  fleet_reported_at: null,
};

/** Serves the update history and records the actions posted to it. */
async function interceptUpdates(page: Page, posted: string[]): Promise<void> {
  await page.route('**/sw-update-signals**', (route: Route) => {
    const request = route.request();
    if (request.method() === 'POST') {
      posted.push(new URL(request.url()).pathname.split('/sw-update-signals/')[1]);
      return route.fulfill({ status: 200, contentType: 'application/json', body: '{}' });
    }
    return route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ items: [FAILED, INSTALLING], total: 2, page: 0, page_size: 20 }),
    });
  });
}

async function openUpdatesTab(page: Page): Promise<void> {
  await page.goto('/master/sw-packages');
  await page.getByRole('tab', { name: '업데이트 기록', exact: true }).click();
  await expect(page.getByRole('tab', { name: '업데이트 기록', exact: true })).toHaveAttribute('aria-selected', 'true');
}

test('software updates: a failed update is installed again or released without the update', async ({ page }) => {
  const posted: string[] = [];
  await interceptUpdates(page, posted);
  await openUpdatesTab(page);

  await page.getByRole('row', { name: /AMR-7/ }).click();
  await expect(page.getByText('the host agent did not answer')).toBeVisible();

  await page.locator('[data-sw-update-retry]').click();
  await expect.poll(() => posted).toEqual([`${FAILED.id}/retry`]);

  // Giving up cannot be undone, so it asks first.
  await page.locator('[data-sw-update-abandon]').click();
  await page.getByRole('dialog').getByRole('button', { name: '업데이트 없이 풀기' }).click();
  await expect.poll(() => posted).toEqual([`${FAILED.id}/retry`, `${FAILED.id}/abandon`]);
});

test('software updates: an install in progress is neither installed again nor given up', async ({ page }) => {
  await interceptUpdates(page, []);
  await openUpdatesTab(page);

  await page.getByRole('row', { name: /AMR-8/ }).click();
  await expect(page.locator('[data-sw-update-retry]')).toBeDisabled();
  await expect(page.locator('[data-sw-update-abandon]')).toBeDisabled();
});

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { E2E_BASE_URL } from './helpers';

const ko = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/common.json', import.meta.url)), 'utf8'),
) as typeof import('../src/locales/ko/common.json');

/**
 * Screens fetched after the first one, when their files do not come: the network drops, or an update of
 * the server takes the files away while the console stays open.
 */

const SETTINGS_FILE = /\/SettingsView/;

const failed = (page: Page) => page.getByRole('alert').filter({ has: page.getByRole('button', { name: ko.error.retry }) });
const retry = (page: Page) => page.getByRole('button', { name: ko.error.retry });
const menu = (page: Page, name: string) => page.getByRole('link', { name, exact: true });
/** The monitor's own head row, which stands with a live solution or without one. */
const monitor = (page: Page) => page.getByText('선택된 솔루션', { exact: true });
const settingsShown = (page: Page) => page.getByRole('heading', { name: ko.nav.settings, exact: true });

/** Counts the pages loaded from now on. */
function countLoads(page: Page) {
  const seen = { loads: 0 };
  page.on('request', (r) => {
    if (r.isNavigationRequest() && r.frame() === page.mainFrame()) seen.loads += 1;
  });
  return seen;
}

test('a screen that could not be fetched leaves the menu and the monitor, and opens once the network is back', async ({
  page,
}) => {
  await page.goto('/fleet');
  await expect(monitor(page)).toBeVisible();
  const seen = countLoads(page);
  // The server is out of reach: neither the screen nor the console itself comes.
  let down = true;
  for (const url of [SETTINGS_FILE, `${E2E_BASE_URL}/`]) {
    await page.route(url, (route) => (down ? route.abort() : route.continue()));
  }

  await menu(page, ko.nav.settings).click();
  await expect(failed(page)).toBeVisible();
  await expect(page.getByRole('banner')).toBeVisible();
  await menu(page, ko.nav.fleet).click();
  await expect(monitor(page)).toBeVisible();
  await expect(failed(page)).toHaveCount(0);

  // A retry with the server still out of reach keeps the page: loading it anew would lose the monitor too.
  await menu(page, ko.nav.settings).click();
  await retry(page).click();
  await expect(failed(page)).toContainText(ko.error.serverSilent);
  expect(seen.loads).toBe(0);

  down = false;
  await retry(page).click();
  await expect(settingsShown(page)).toBeVisible();
  await expect(failed(page)).toHaveCount(0);
});

/** The development server writes no list of files into the page, as the build does (`scripts/laterFiles.ts`). */
async function listFiles(page: Page, list: Record<string, string[]>) {
  await page.route(`${E2E_BASE_URL}/fleet`, async (route) => {
    const answer = await route.fetch();
    const written = `<script type="application/json" id="later-files">${JSON.stringify(list)}</script>`;
    await route.fulfill({ response: answer, body: (await answer.text()).replace('<head>', `<head>${written}`) });
  });
}
const SETTINGS_FILES = {
  'features/settings/SettingsView': ['src/features/settings/SettingsView.tsx', 'src/features/settings/LoginSettings.tsx'],
};

for (const [what, file] of [
  ['its own file', SETTINGS_FILE],
  ['a file it brings along', /\/LoginSettings/],
] as const) {
  test(`a screen opens by itself when the connection drops once (${what})`, async ({ page }) => {
    await listFiles(page, SETTINGS_FILES);
    await page.goto('/fleet');
    await expect(monitor(page)).toBeVisible();
    const seen = countLoads(page);
    let asked = 0;
    await page.route(file, (route) => ((asked += 1) === 1 ? route.abort('connectionrefused') : route.continue()));
    // Nobody is told of a drop the console rode out.
    let told = false;
    void failed(page).waitFor().then(
      () => (told = true),
      () => undefined,
    );

    await menu(page, ko.nav.settings).click();
    await expect(settingsShown(page)).toBeVisible();
    expect(asked).toBeGreaterThan(1);
    expect(told).toBe(false);
    expect(seen.loads).toBe(0);
  });
}

test('a screen that does not come is asked for three times, and opens on the same page once the link is back', async ({ page }) => {
  await listFiles(page, SETTINGS_FILES);
  await page.goto('/fleet');
  await expect(monitor(page)).toBeVisible();
  const seen = countLoads(page);
  let asked = 0;
  let down = true;
  await page.route(SETTINGS_FILE, (route) => {
    asked += 1;
    return down ? route.abort('connectionrefused') : route.continue();
  });
  await menu(page, ko.nav.settings).click();
  await expect(failed(page)).toBeVisible();
  expect(asked).toBe(3);
  await page.waitForTimeout(4_000);
  expect(asked).toBe(3);

  // The browser was given no failed import to remember, so the page need not be loaded anew.
  down = false;
  await retry(page).click();
  await expect(settingsShown(page)).toBeVisible();
  expect(seen.loads).toBe(0);
});

test('a file an update took away is asked for once', async ({ page }) => {
  await listFiles(page, SETTINGS_FILES);
  await page.goto('/fleet');
  await expect(monitor(page)).toBeVisible();
  let asked = 0;
  await page.route(SETTINGS_FILE, (route) => {
    asked += 1;
    return route.fulfill({ status: 404, body: '' });
  });
  await menu(page, ko.nav.settings).click();
  await expect(failed(page)).toBeVisible();
  expect(asked).toBe(1);
});

for (const [what, answer] of [
  ['not found', { status: 404, body: '' }],
  ['answered with the console page', { status: 200, contentType: 'text/html', body: '<!doctype html><title>Probe</title>' }],
] as const) {
  test(`a screen whose file an update took away (${what}) opens after a retry loads the page anew`, async ({ page }) => {
    await page.goto('/fleet');
    await expect(monitor(page)).toBeVisible();
    const seen = countLoads(page);
    // Only a page loaded after the update knows the new file.
    await page.route(SETTINGS_FILE, (route) => (seen.loads === 0 ? route.fulfill(answer) : route.continue()));

    await menu(page, ko.nav.settings).click();
    await expect(failed(page)).toBeVisible();
    await expect(page.getByRole('banner')).toBeVisible();
    await retry(page).click();
    await expect(settingsShown(page)).toBeVisible();
    expect(seen.loads).toBe(1);
  });
}

test('a screen that never comes loads the page anew only when asked to', async ({ page }) => {
  await page.goto('/fleet');
  await expect(monitor(page)).toBeVisible();
  const seen = countLoads(page);
  await page.route(SETTINGS_FILE, (route) => route.fulfill({ status: 404, body: '' }));

  await menu(page, ko.nav.settings).click();
  await expect(failed(page)).toBeVisible();
  expect(seen.loads).toBe(0);
  await retry(page).click();
  await expect.poll(() => seen.loads).toBe(1);
  await expect(failed(page)).toBeVisible();
  // Long enough for a page that kept reloading to have done so.
  await page.waitForTimeout(3_000);
  expect(seen.loads).toBe(1);
  await expect(failed(page)).toBeVisible();
});

test('a full-screen editor that could not be fetched has a way back to the monitor', async ({ page }) => {
  await page.route(/\/LayoutEditorView/, (route) => route.abort());
  await page.goto('/solutions/00000000-0000-0000-0000-000000000000/layout');
  await expect(failed(page)).toBeVisible();
  await page.getByRole('link', { name: ko.error.toMonitor }).click();
  await expect(monitor(page)).toBeVisible();
});

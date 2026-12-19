import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, test } from './fixtures';
import { fleetRoute } from './helpers';

// Text comes from the bundle: hardcoding it would break the test on every translation fix,
// which is not a regression. What this pins is structure (role, aria, path).
const ko = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/locales/ko/common.json', import.meta.url)), 'utf8'),
) as typeof import('../src/locales/ko/common.json');

/**
 * App shell e2e: the frame around every screen (app bar, breadcrumb, SideNav, history
 * buttons). It spans all screens, so no per-view test covers it.
 */

test('the app bar shows the product name, not the screen name', async ({ page }) => {
  await page.goto('/fleet');
  const banner = page.getByRole('banner');
  await expect(banner.getByText(ko.app.brand, { exact: true })).toBeVisible();
  await expect(banner.getByText(ko.app.brandSub, { exact: true })).toBeVisible();

  // The app bar text stays the same on master data. It must not name a screen, which would
  // clash with the SideNav's monitoring item.
  await page.getByRole('link', { name: ko.nav.users, exact: true }).click();
  await page.waitForURL('**/master/users');
  await expect(banner.getByText(ko.app.brand, { exact: true })).toBeVisible();
});

test('off the fleet view the bell still counts standing alarms and no outage is claimed', async ({ page }) => {
  // The live demo floor's fleet answers its status read with three standing alarms.
  const cors = { 'access-control-allow-origin': '*', 'access-control-allow-headers': '*' };
  await page.route(fleetRoute('status$'), (route) =>
    route.request().method() === 'OPTIONS'
      ? route.fulfill({ status: 204, headers: cors })
      : route.fulfill({
          status: 200,
          headers: cors,
          contentType: 'application/json',
          body: JSON.stringify({ epoch: 'e', handover_overdue: false, host: 'h', phase: 'serving', version: '0', active_alarms: 3 }),
        }),
  );
  await page.goto('/master/users');

  await expect(page.getByTestId('appbar-alarms').locator('.MuiBadge-badge')).toHaveText('3');
  // The socket is closed here on purpose; the status bar does not call that a disconnection.
  await expect(page.locator('footer')).not.toContainText('관제 서버');
});

test('the breadcrumb follows section / screen', async ({ page }) => {
  await page.goto('/fleet');
  const crumb = page.getByLabel(ko.nav.breadcrumb);
  await expect(crumb).toContainText(ko.nav.section.operations);
  await expect(crumb).toContainText(ko.nav.fleet);

  await page.getByRole('link', { name: ko.nav.users, exact: true }).click();
  await page.waitForURL('**/master/users');
  await expect(crumb).toContainText(ko.nav.section.master);
  await expect(crumb).toContainText(ko.nav.users);

  // Solutions section: the menu says manage, the breadcrumb has two parts (solutions / solution management), and the title is the last part.
  await page.getByRole('link', { name: ko.nav.solutions, exact: true }).click();
  await page.waitForURL('**/solutions');
  await expect(crumb).toContainText(ko.nav.section.solutions);
  await expect(crumb).toContainText(ko.nav.page.solutions);
  await expect(page.getByRole('heading', { name: ko.nav.page.solutions, exact: true })).toBeVisible();

  // There is no promotion item; the gate tab in the solution detail does promotion. No deploy item
  // either: the software screen, the order dialog's update tab and the solution detail deploy. No
  // rules item: standing order rules are the order simulation's schedules.
  for (const removed of ['승격', '배포', '규칙']) {
    await expect(page.getByRole('link', { name: removed, exact: true })).toHaveCount(0);
  }
  // The rules address is gone too; the global `*` route catches it.
  await page.goto('/rules');
  await page.waitForURL('**/fleet');
});

test('screens kept out of this release: no menu entry, and their address opens the main screen', async ({ page }) => {
  await page.goto('/fleet');
  const desktopNav = page.locator('[data-nav="desktop"]');
  // Positive control: the menu is drawn, so the zero counts below are not an empty scope.
  await expect(desktopNav.getByRole('link', { name: ko.nav.fleet, exact: true })).toBeVisible();
  for (const label of [ko.nav.compare, ko.nav.environment]) {
    await expect(desktopNav.getByRole('link', { name: label, exact: true })).toHaveCount(0);
  }
  // Robots also appear under master data, so look only inside the simulation section.
  await expect(
    desktopNav.locator('[data-nav-section="simulation"]').getByRole('link', { name: ko.nav.robotSim, exact: true }),
  ).toHaveCount(0);

  for (const path of ['/solutions/compare', '/simulation/robots', '/simulation/environment']) {
    await page.goto(path);
    await page.waitForURL('**/fleet');
    await expect(page.getByTestId('placeholder-coming-soon')).toHaveCount(0);
  }
});

test('SideNav collapse: labels go but navigation stays through tooltips', async ({ page }) => {
  await page.goto('/fleet');
  await expect(page.getByRole('link', { name: ko.nav.users, exact: true })).toBeVisible();

  // Scope to the desktop Drawer: the mobile temporary Drawer is `keepMounted`, so it stays in
  // the DOM while off screen, and counting across the document would catch its labels.
  const desktopNav = page.locator('[data-nav="desktop"]');
  // Positive control: assert the label is there before collapsing. Without it, the
  // `toHaveCount(0)` below also passes when the scope is empty, for example while the selector
  // points at a class that does not exist.
  await expect(desktopNav.getByText(ko.nav.section.master, { exact: true })).toBeVisible();

  await page.getByRole('button', { name: ko.nav.collapse }).click();
  // Collapsing removes the section labels; the links keep their accessible names (tooltips).
  await expect(page.getByRole('button', { name: ko.nav.expand })).toBeVisible();
  await expect(desktopNav.getByText(ko.nav.section.master, { exact: true })).toHaveCount(0);

  await page.getByRole('button', { name: ko.nav.expand }).click();
  await expect(page.getByRole('link', { name: ko.nav.users, exact: true })).toBeVisible();
});

test('simulation is its own section, with the order simulation in it', async ({ page }) => {
  await page.goto('/fleet');
  const desktopNav = page.locator('[data-nav="desktop"]');
  await expect(desktopNav.getByText(ko.nav.section.simulation, { exact: true })).toBeVisible();

  // Section order = operations / solutions / simulation / master data. The order follows
  // the IA rule of descending use frequency, so a swap means the rule broke.
  const labels = await desktopNav
    .locator('.MuiListSubheader-root')
    .allInnerTexts();
  expect(labels).toEqual([
    ko.nav.section.operations,
    ko.nav.section.solutions,
    ko.nav.section.simulation,
    ko.nav.section.master,
    // System (settings): the home of the Solution server's global values, at the bottom.
    ko.nav.section.system,
  ]);

  const simulationList = desktopNav.locator('[data-nav-section="simulation"]');
  await simulationList.getByRole('link', { name: ko.nav.orderSim, exact: true }).click();
  await page.waitForURL('**/simulation/orders');
  await expect(page.getByLabel(ko.nav.breadcrumb)).toContainText(ko.nav.section.simulation);
});

test('back and forward are disabled with nowhere to go', async ({ page }) => {
  await page.goto('/fleet');
  const back = page.getByRole('button', { name: ko.nav.back });
  const forward = page.getByRole('button', { name: ko.nav.forward });
  // On the first screen neither direction has anywhere to go. An enabled arrow here would be
  // a button that does nothing, which reads as broken.
  await expect(back).toBeDisabled();
  await expect(forward).toBeDisabled();

  await page.getByRole('link', { name: ko.nav.users, exact: true }).click();
  await page.waitForURL('**/master/users');
  await expect(back).toBeEnabled();
  await expect(forward).toBeDisabled();

  await back.click();
  await page.waitForURL('**/fleet');
  await expect(forward).toBeEnabled();

  await forward.click();
  await page.waitForURL('**/master/users');
});

// The e2e console is the Vite development build, where React leaves a timing measure on every
// component render; the browser never drops them, so a long session must clear them itself.
test('the development build clears the timing measures renders leave behind', async ({ page }) => {
  test.setTimeout(60_000);
  await page.goto('/master/robots');
  await expect(page.getByRole('heading', { name: '로봇', exact: true })).toBeVisible();
  await page.evaluate(() => performance.measure('e2e-sweep-probe'));
  await expect
    .poll(() => page.evaluate(() => performance.getEntriesByName('e2e-sweep-probe').length), { timeout: 30_000 })
    .toBe(0);
});

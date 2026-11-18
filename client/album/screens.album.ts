import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import AxeBuilder from '@axe-core/playwright';
import { test, type Page } from '@playwright/test';
import { apiToken, genericRowByName, rowByName } from '../e2e/helpers';
import { SEED } from '../e2e/seed-data';
import { mockFleet } from './fleetMock';

/**
 * One photograph per screen and theme, plus that screen's axe violations.
 *
 * Shots are taken at the viewport (what an operator sees without scrolling), not the full page.
 * A step that cannot find its row or button still takes the shot and records the miss, so one
 * changed screen does not hide the rest of the album.
 */

const OUT = process.env.ALBUM_OUT!;
mkdirSync(OUT, { recursive: true });

type Theme = 'light' | 'dark';
const THEMES: Theme[] = ['light', 'dark'];

interface Shot {
  id: string;
  /** Screen type the album groups by: the three kinds the review fixes by type. */
  group: 'fleet' | 'master' | 'solution' | 'simulation' | 'other';
  path: string | ((page: Page) => Promise<string>);
  /** Seeded row to select so the detail pane shows; `generic` rows are system types. */
  select?: { name: string; generic?: boolean };
  /** Button to press once the screen is up (an add dialog, the order dialog). */
  press?: string;
  /** Several to press in turn, for a state a single press does not reach (a robot's popup). */
  steps?: string[];
  fleet?: boolean;
  anonymous?: boolean;
}

/** Looks a seeded solution up by name, for routes that carry its id. */
async function solutionId(page: Page): Promise<string> {
  const token = await apiToken(page.request);
  const res = await page.request.get('/api/v1/solutions?page_size=200', {
    headers: { Authorization: `Bearer ${token}` },
  });
  const items = ((await res.json()) as { items: { id: string; name: string }[] }).items;
  return items.find((s) => s.name === SEED.solution)?.id ?? '';
}

const SHOTS: Shot[] = [
  { id: 'fleet', group: 'fleet', path: '/fleet', fleet: true },
  { id: 'fleet-order-dialog', group: 'fleet', path: '/fleet', fleet: true, press: '[data-primary-action]' },
  {
    id: 'fleet-robot-popup',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: ['[data-chip="robot"]', '[role="option"]:has-text("E2E-AMR-002")'],
  },
  {
    id: 'fleet-navigation',
    group: 'fleet',
    path: '/fleet',
    fleet: true,
    steps: ['[data-chip="robot"]', '[role="option"]:has-text("E2E-AMR-001")', '[data-popup-follow]'],
  },
  { id: 'fleet-map-options', group: 'fleet', path: '/fleet', fleet: true, press: '[aria-label="표시 옵션"]' },
  { id: 'rules', group: 'other', path: '/rules' },
  { id: 'analysis', group: 'other', path: '/analysis' },
  { id: 'solutions', group: 'solution', path: '/solutions', select: { name: SEED.solution } },
  { id: 'layout-editor', group: 'solution', path: async (page) => `/solutions/${await solutionId(page)}/layout` },
  { id: 'sim-orders', group: 'simulation', path: '/simulation/orders' },
  { id: 'sim-robots', group: 'simulation', path: '/simulation/robots' },
  { id: 'sim-environment', group: 'simulation', path: '/simulation/environment' },
  { id: 'organizations', group: 'master', path: '/master/organizations', select: { name: SEED.organization } },
  { id: 'organizations-add', group: 'master', path: '/master/organizations', press: 'role=button[name="추가"]' },
  { id: 'users', group: 'master', path: '/master/users', select: { name: SEED.user } },
  { id: 'users-add', group: 'master', path: '/master/users', press: 'role=button[name="추가"]' },
  { id: 'robots', group: 'master', path: '/master/robots', select: { name: SEED.robotModel } },
  { id: 'robots-add', group: 'master', path: '/master/robots', press: 'role=button[name="추가"]' },
  { id: 'equipments', group: 'master', path: '/master/equipments', select: { name: '충전기', generic: true } },
  { id: 'equipments-add', group: 'master', path: '/master/equipments', press: 'role=button[name="추가"]' },
  { id: 'payloads', group: 'master', path: '/master/payloads', select: { name: SEED.payload } },
  { id: 'payload-tags', group: 'master', path: '/master/payload-tags' },
  { id: 'protocols', group: 'master', path: '/master/protocols' },
  { id: 'work-instructions', group: 'master', path: '/master/work-instructions', select: { name: SEED.workInstruction } },
  { id: 'job-templates', group: 'master', path: '/master/job-templates', select: { name: SEED.jobTemplate } },
  { id: 'backgrounds', group: 'master', path: '/master/backgrounds', select: { name: SEED.map } },
  { id: 'sw-packages', group: 'master', path: '/master/sw-packages' },
  { id: 'settings', group: 'other', path: '/settings' },
  { id: 'login', group: 'other', path: '/login', anonymous: true },
];

/** Gives the page a moment after the network goes quiet; fonts and the map draw after data. */
async function settle(page: Page): Promise<void> {
  await page.waitForLoadState('networkidle', { timeout: 15_000 }).catch(() => undefined);
  await page.waitForTimeout(700);
}

for (const shot of SHOTS) {
  for (const theme of THEMES) {
    test(`${shot.id} (${theme})`, async ({ browser, page: signedIn }) => {
      // A context made inside a test inherits the project's stored login; an empty storage state
      // is what signs it out, so /login does not redirect to the fleet view.
      const context = shot.anonymous
        ? await browser.newContext({ viewport: { width: 1440, height: 900 }, storageState: { cookies: [], origins: [] } })
        : null;
      const page = context ? await context.newPage() : signedIn;
      const misses: string[] = [];
      await page.addInitScript((mode) => localStorage.setItem('probe.themeMode', mode), theme);
      if (shot.fleet) await mockFleet(page);

      const path = typeof shot.path === 'string' ? shot.path : await shot.path(page);
      await page.goto(path);
      await settle(page);

      if (shot.select) {
        const row = shot.select.generic ? genericRowByName(page, shot.select.name) : rowByName(page, shot.select.name);
        await row
          .first()
          .click({ timeout: 5_000 })
          .catch(() => misses.push(`row ${shot.select!.name}`));
        await settle(page);
      }
      for (const selector of shot.steps ?? (shot.press ? [shot.press] : [])) {
        await page
          .locator(selector)
          .first()
          .click({ timeout: 5_000 })
          .catch(() => misses.push(`button ${selector}`));
        await settle(page);
      }

      await page.screenshot({ path: join(OUT, `${shot.id}-${theme}.png`) });
      const axe = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
      const violations = axe.violations.map((v) => ({ id: v.id, impact: v.impact, nodes: v.nodes.length }));
      writeFileSync(
        join(OUT, `${shot.id}-${theme}.json`),
        JSON.stringify({ id: shot.id, group: shot.group, theme, path, misses, violations }, null, 2),
      );
      await context?.close();
    });
  }
}

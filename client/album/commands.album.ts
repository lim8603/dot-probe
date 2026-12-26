import { test, type Page } from '@playwright/test';
import { ROBOTS, mockFleet } from './fleetMock';

/**
 * A position sent to a robot from the control map, stage by stage. Each stage is a frame of the
 * contract laid over the mock fleet's, so the shots show the whole screen around it.
 */

const OUT = process.env.ALBUM_OUT!;

/** Adds `robot` to the first robot of every frame. */
async function fleetWith(page: Page, theme: string, robot: Record<string, unknown>) {
  await page.addInitScript(
    ([mode, over]) => {
      localStorage.setItem('probe.themeMode', mode as string);
      const parse = JSON.parse;
      JSON.parse = function (text: string, reviver?: never) {
        const value = parse(text, reviver);
        if (value && typeof value === 'object' && Array.isArray(value.robots) && 'chargers' in value) {
          Object.assign(value.robots[0], over);
        }
        return value;
      };
    },
    [theme, robot] as const,
  );
  await page.route('**/auth/me/language', (route) => route.fulfill({ status: 204 }));
  // Four robots inside the demo site, so the popup and the markers stand on the map.
  const spots = [[8, 5], [13, 11], [20, 6], [17, 16]];
  await mockFleet(page, ROBOTS.map((r, i) => ({ ...r, x: spots[i][0], y: spots[i][1], status: i === 0 ? 'Ready' : r.status })));
  await page.goto('/fleet');
  await page.waitForTimeout(1_500);
}

async function pickFirst(page: Page) {
  await page.locator('[data-chip="robot"]').click();
  await page.getByRole('listbox').getByText(ROBOTS[0].serial, { exact: true }).first().click();
  await page.waitForTimeout(700);
}

const now = Date.now();
const sent = { request_id: 'q', x: 2.5, y: 2.5, theta: 0, by: 'u1', sent_ms: now, answered_ms: now };
const POSE: Record<string, Record<string, unknown>> = {
  sent: { pose_request: { ...sent, state: 'sent', answered_ms: null } },
  refused: { pose_request: { ...sent, state: 'refused', refusal: 'pose_too_far', off_mm: 3240, off_mrad: 350 } },
  finding: { localized: false, pose_request: { ...sent, state: 'taken' } },
  found: { pose_request: { ...sent, state: 'taken' } },
  unsupported: { localized: false, pose_blocked: 'pose_not_supported' },
};
for (const theme of ['light', 'dark'] as const) {
  for (const [name, robot] of Object.entries(POSE)) {
    test(`pose ${name} ${theme}`, async ({ page }) => {
      await fleetWith(page, theme, robot);
      await pickFirst(page);
      await page.screenshot({ path: `${OUT}/pose-${name}-${theme}.png` });
    });
  }
  test(`pose review ${theme}`, async ({ page }) => {
    await fleetWith(page, theme, {});
    await pickFirst(page);
    await page.locator('[data-popup-send-pose]').click();
    // Apart enough, each press from the one before, not to read as a double click.
    await page.waitForTimeout(500);
    const map = (await page.locator('.ol-viewport').first().boundingBox())!;
    await page.mouse.click(map.x + map.width * 0.55, map.y + map.height * 0.6);
    await page.waitForTimeout(500);
    await page.mouse.click(map.x + map.width * 0.65, map.y + map.height * 0.5);
    await page.waitForTimeout(400);
    await page.screenshot({ path: `${OUT}/pose-review-${theme}.png` });
  });
}

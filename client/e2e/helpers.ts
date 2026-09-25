import { fileURLToPath } from 'node:url';
import { expect, type APIRequestContext, type Page } from '@playwright/test';

/**
 * Shared helpers for the live-server e2e specs.
 *
 * Assumes the Solution server (:8080) runs with PostgreSQL (the bootstrap admin/admin
 * account is seeded on start) and vite dev (:5173) proxies /api; see playwright.config.ts.
 * UI text is matched in the default language (ko).
 */

export const ADMIN_USER = process.env.E2E_ADMIN_USERNAME ?? 'admin';
export const ADMIN_PASS = process.env.E2E_ADMIN_PASSWORD ?? 'admin';
/**
 * The bootstrap Developer account, seeded together with admin. An Administrator cannot
 * create a Developer (it sits above Administrator in the role order), so specs that need
 * Developer-only paths sign in as this account.
 */
export const DEVELOPER_USER = process.env.E2E_DEVELOPER_USERNAME ?? 'developer';
export const DEVELOPER_PASS = process.env.E2E_DEVELOPER_PASSWORD ?? 'developer';

/**
 * Login session that auth.setup.ts saves and the chromium project inherits.
 *
 * Anchored to this module rather than the cwd: Playwright resolves the path against the
 * cwd for both write and read, so a relative path run from outside client/ would put the
 * token file outside the gitignored client/e2e/.auth/.
 */
export const STORAGE_STATE = fileURLToPath(new URL('.auth/admin.json', import.meta.url));

/** Signs in through the UI as the given account, starting from an empty session (a block that clears `storageState`). */
export async function loginAs(page: Page, username: string, password: string) {
  await page.goto('/login');
  await page.getByLabel('아이디').fill(username);
  await page.getByLabel('비밀번호', { exact: true }).fill(password);
  await page.getByRole('button', { name: '로그인', exact: true }).click();
  await page.waitForURL('**/fleet');
}

/** Signs in through the UI as admin. Only auth.setup.ts uses it; specs start from the saved storageState. */
export async function loginAsAdmin(page: Page) {
  await loginAs(page, ADMIN_USER, ADMIN_PASS);
}

/** API token for the account, or `null` when login fails so a spec can skip on a DB without that account. */
export async function apiTokenAs(
  request: APIRequestContext,
  username: string,
  password: string,
): Promise<string | null> {
  const res = await request.post('/api/v1/auth/login', { data: { username, password } });
  if (!res.ok()) return null;
  return ((await res.json()) as { access_token: string }).access_token;
}

/** Admin API token; fails the test when admin cannot log in. */
export async function apiToken(request: APIRequestContext): Promise<string> {
  const token = await apiTokenAs(request, ADMIN_USER, ADMIN_PASS);
  expect(token, 'admin API login').not.toBeNull();
  return token!;
}

/** DataGrid row whose cell text matches exactly, so 'admin' does not also match 'smoke-admin'. */
export function rowByName(page: Page, name: string) {
  return page
    .getByRole('row')
    .filter({ has: page.getByRole('gridcell', { name, exact: true }) });
}

/**
 * Clicks a tool and waits for its hint text to switch, so a following map click is not
 * lost before the tool attaches.
 */
export async function selectTool(page: Page, name: string, hint: string): Promise<void> {
  await page.getByRole('button', { name, exact: true }).click();
  await expect(page.getByText(hint)).toBeVisible();
}

/**
 * Waits until the map can hit-test a node at the given screen point.
 *
 * The layer count (`nodes-layer-count`) is React state, so it rises before the map has drawn
 * the feature even once. OpenLayers' `forEachFeatureAtPixel` reads the rendered frame, so a
 * click right after the count rises lands on an empty frame at a speed no person reaches,
 * and the port tool silently finds no node. Only a test is that fast, so the wait belongs
 * here rather than in the product.
 */
export async function waitForNodeHitTestable(page: Page, screen: [number, number]): Promise<void> {
  const viewport = page.getByTestId('layout-canvas').locator('.ol-viewport').first();
  const box = (await viewport.boundingBox())!;
  const pixel = [screen[0] - box.x, screen[1] - box.y];
  await expect
    .poll(
      () =>
        page.evaluate((px) => {
          const hook = (
            window as unknown as {
              __probeLayoutTest?: {
                map: {
                  forEachFeatureAtPixel(
                    pixel: number[],
                    cb: (f: { get(k: string): unknown }) => unknown,
                    opts: { hitTolerance: number },
                  ): unknown;
                };
              };
            }
          ).__probeLayoutTest;
          if (!hook) return false;
          return (
            hook.map.forEachFeatureAtPixel(
              px,
              (f) => (f.get('featureKind') === 'node' ? true : undefined),
              { hitTolerance: 6 },
            ) === true
          );
        }, pixel),
      { message: 'the map should hit-test a node at that point' },
    )
    .toBe(true);
}

import { fileURLToPath } from 'node:url';
import { expect, type APIRequestContext, type Page } from '@playwright/test';

/**
 * Shared helpers for the live-server e2e specs.
 *
 * Assumes the Solution server runs with PostgreSQL (the bootstrap admin/admin account is
 * seeded on start) and vite dev (E2E_BASE_URL) proxies /api to it; see playwright.config.ts.
 * UI text is matched in Korean, the language the configs set the browser to.
 */

/**
 * Port of the vite dev server the specs drive. Set E2E_VITE_PORT to run beside a stack that
 * already holds 5173; playwright.config.ts then also requires VITE_API_PROXY_TARGET.
 */
export const E2E_VITE_PORT = Number(process.env.E2E_VITE_PORT ?? 5173);
export const E2E_BASE_URL = `http://localhost:${E2E_VITE_PORT}`;

export const ADMIN_USER = process.env.E2E_ADMIN_USERNAME ?? 'admin';
const ADMIN_PASS = process.env.E2E_ADMIN_PASSWORD ?? 'admin';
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

/**
 * Opens the console with the saved session shown as an Operator's; the tokens stay the admin's. To be
 * called before the first page load. The role is kept through a refresh as well, which brings the
 * account's own: a whole run outlasts the token it starts with.
 */
export async function showAsOperator(page: Page) {
  await page.addInitScript(() => {
    const saved = JSON.parse(localStorage.getItem('probe.auth') ?? 'null') as { user?: object } | null;
    if (saved?.user) {
      localStorage.setItem('probe.auth', JSON.stringify({ ...saved, user: { ...saved.user, role: 'operator' } }));
    }
  });
  await page.route('**/api/v1/auth/refresh', async (route) => {
    const response = await route.fetch();
    if (!response.ok()) return route.fulfill({ response });
    return route.fulfill({ response, json: { ...((await response.json()) as object), role: 'Operator' } });
  });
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

/**
 * The user form requires an organization (ADR-030). Pick an active one by name up front:
 * picking by position (nth) would quietly choose "unassigned" as soon as the option order
 * changes, and saving would be blocked.
 */
export async function firstActiveOrganizationName(request: APIRequestContext) {
  const token = await apiToken(request);
  const res = await request.get('/api/v1/organizations?page=0&page_size=50&sort=name:asc', {
    headers: { Authorization: `Bearer ${token}` },
  });
  const body = (await res.json()) as { items: Array<{ name: string; state: string }> };
  const active = body.items.find((o) => o.state === 'Active');
  expect(active, 'the user form needs at least one active organization').toBeTruthy();
  return active!.name;
}

/**
 * Port of the fleet address the e2e console is built with. No fleet server runs there: specs
 * stub its socket and the routes they read, and whatever they leave alone is refused. It is not
 * the stack's 8081, so a run beside a stack never sends that fleet a request.
 */
const E2E_FLEET_PORT = 18081;

/** The fleet console socket the specs stub (`routeWebSocket`); the e2e vite builds the console with it. */
export const FLEET_WS_URL = `ws://127.0.0.1:${E2E_FLEET_PORT}/ws`;

/** The e2e fleet's HTTP base, for specs that fetch or route its REST paths. */
export const FLEET_HTTP_URL = `http://127.0.0.1:${E2E_FLEET_PORT}`;

/** Matches a request to the e2e fleet whose path (after the leading `/`) matches `path`, a regex source. */
export function fleetRoute(path: string): RegExp {
  return new RegExp(`:${E2E_FLEET_PORT}/${path}`);
}

const DOWN_FLEET_PORT = E2E_FLEET_PORT + 1;

/**
 * A main fleet that is down, to list before {@link FLEET_WS_URL} as its backup: after
 * {@link refuseDownFleet} every request to it is refused at once, as from a host whose fleet died.
 */
export const DOWN_FLEET_WS_URL = `ws://127.0.0.1:${DOWN_FLEET_PORT}/ws`;

/** Refuses every request to {@link DOWN_FLEET_WS_URL}. */
export async function refuseDownFleet(page: Page): Promise<void> {
  await page.route(new RegExp(`:${DOWN_FLEET_PORT}/`), (route) => route.abort('connectionrefused'));
}

/**
 * A fleet install reached at the stand-in fleet `solution-serve-test` runs, to name as a live
 * solution's main: a live solution needs one (ADR-082) and the suite runs without a real
 * fleet. The same host name gets the same install back; the console reaches it at
 * [`FLEET_WS_URL`].
 */
export async function standInFleetInstall(
  request: APIRequestContext,
  auth: { headers: Record<string, string> },
  hostName: string,
): Promise<string> {
  const res = await request.post('/api/v1/test-support/stand-in-fleet-installs', {
    ...auth,
    data: { host_name: hostName, console_url: FLEET_WS_URL },
  });
  expect(res.status(), `stand-in fleet install: ${await res.text()}`).toBe(201);
  return ((await res.json()) as { id: string }).id;
}

/** DataGrid row whose cell text matches exactly, so 'admin' does not also match 'smoke-admin'. */
export function rowByName(page: Page, name: string) {
  return page
    .getByRole('row')
    .filter({ has: page.getByRole('gridcell', { name, exact: true }) });
}

/**
 * The seeded (generic) row whose name cell reads `label`. A seeded equipment type is named after
 * its kind, so the kind cell of every type of that kind reads the same label; only the seeded
 * row also carries the generic mark, which the kind cell appends as grey text ("충전기 · 범용").
 */
export function genericRowByName(page: Page, label: string) {
  return rowByName(page, label).filter({ has: page.getByRole('gridcell', { name: /· 범용$/ }) });
}

/**
 * Clicks a tool and waits until it reads as pressed (and, for a drawing tool, its hint shows), so a
 * following map click is not lost before the tool attaches.
 */
export async function selectTool(page: Page, name: string, hint?: string): Promise<void> {
  const button = page.getByRole('button', { name, exact: true });
  await button.click();
  await expect(button).toHaveAttribute('aria-pressed', 'true');
  if (hint) await expect(page.getByText(hint)).toBeVisible();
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

/**
 * Clicks a map point until `shown` holds, looking before each click rather than after it.
 *
 * OpenLayers reports a click 250 ms late, once it is sure no second click makes a double click.
 * Clicking first and looking after leaves the last click pending while an earlier one has already
 * selected: it lands a moment later, and if the test has changed the map meanwhile (a link
 * re-pointed elsewhere), on nothing, which clears the selection. Looking first sends no click once
 * the goal holds. The retries stay past the 250 ms window, inside which two clicks zoom the map.
 */
export async function clickMapUntil(page: Page, screen: [number, number], shown: () => Promise<boolean>): Promise<void> {
  await expect
    .poll(
      async () => {
        if (await shown()) return true;
        await page.mouse.click(screen[0], screen[1]);
        return false;
      },
      { intervals: [400, 600, 1000] },
    )
    .toBe(true);
}

/**
 * The files the console fetches before it imports `part`, the part's own first. A built console has the list
 * in its page (`scripts/laterFiles.ts`); the development server has none, so `files` are written into the
 * page at `path` as the build would.
 */
export async function laterFilesOf(page: Page, path: string, part: string, files: string[]): Promise<string[]> {
  const list = (html: string) => /id="later-files">(.*?)<\/script>/s.exec(html)?.[1];
  const built = list(await (await page.request.get(`${E2E_BASE_URL}${path}`)).text());
  if (built) return (JSON.parse(built) as Record<string, string[]>)[part];
  await page.route(`${E2E_BASE_URL}${path}`, async (route) => {
    const answer = await route.fetch();
    const written = `<script type="application/json" id="later-files">${JSON.stringify({ [part]: files })}</script>`;
    await route.fulfill({ response: answer, body: (await answer.text()).replace('<head>', `<head>${written}`) });
  });
  return files;
}

/** The curve kernel's file itself, not the module by which the development server tells its address. */
export const isKernelFile = (url: URL) => /probe_world_bg.*\.wasm$/.test(url.pathname) && !url.searchParams.has('url');

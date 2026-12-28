import { resolve } from 'node:path';
import { defineConfig, devices } from '@playwright/test';
import { E2E_BASE_URL, E2E_VITE_PORT, FLEET_WS_URL, STORAGE_STATE } from './e2e/helpers';

/**
 * Screen album: photographs every console screen in light and dark and counts accessibility
 * violations per screen, so the state of the whole client can be seen on one page and compared
 * before and after a change. Not part of `npm run e2e`; it asserts nothing about behaviour.
 *
 * Runs against the same separated e2e server as the suite (see `playwright.config.ts`) and reuses
 * its login and fixed demo seed, so every screen has the same rows to show on every run:
 *
 * ```powershell
 * $env:E2E_VITE_PORT = "5273"
 * $env:VITE_API_PROXY_TARGET = "http://localhost:8180"
 * npm run album                 # shots and axe results into storages/album/<stamp>/
 * node album/build.ts <dir>     # the page that shows them
 * ```
 */
if (process.env.E2E_VITE_PORT && !process.env.VITE_API_PROXY_TARGET) {
  throw new Error('E2E_VITE_PORT is set but VITE_API_PROXY_TARGET is not; point it at the e2e server.');
}

// One folder per run, named once here (local time) so every worker writes into the same one.
const localNow = new Date(Date.now() - new Date().getTimezoneOffset() * 60_000);
process.env.ALBUM_OUT ??= resolve(
  import.meta.dirname,
  '..',
  'storages',
  'album',
  localNow.toISOString().slice(0, 16).replace(/[:T]/g, '-'),
);

export default defineConfig({
  fullyParallel: false,
  workers: 1,
  retries: 0,
  reporter: 'list',
  timeout: 120_000,
  expect: { timeout: 15_000 },
  use: {
    baseURL: E2E_BASE_URL,
    // The album finds things by their Korean texts, and the console opens in the browser's language.
    locale: 'ko-KR',
    // The width the review measured the screens at (side nav, list, detail and aside together).
    viewport: { width: 1440, height: 900 },
  },
  projects: [
    { name: 'setup', testDir: './e2e', testMatch: /auth\.setup\.ts/ },
    { name: 'seed', testDir: './e2e', testMatch: /seed\.setup\.ts/, dependencies: ['setup'] },
    {
      name: 'album',
      testDir: './album',
      testMatch: /.*\.album\.ts/,
      use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 }, storageState: STORAGE_STATE },
      dependencies: ['seed'],
    },
  ],
  webServer: {
    command: `npm run dev -- --port ${E2E_VITE_PORT} --strictPort`,
    url: E2E_BASE_URL,
    reuseExistingServer: !process.env.CI,
    timeout: 60_000,
    // The e2e fleet address, as in playwright.config.ts: never the stack's fleet on 8081.
    env: { ...process.env, VITE_FLEET_WS_URL: FLEET_WS_URL },
  },
});

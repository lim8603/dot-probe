import { defineConfig, devices } from '@playwright/test';
import { E2E_BASE_URL, E2E_VITE_PORT, FLEET_WS_URL, STORAGE_STATE } from './e2e/helpers';

/**
 * Browser E2E against real servers.
 *
 * This config starts the vite dev server itself (webServer), but **the Solution server must
 * already be running**:
 *
 * ```powershell
 * # 1) Data tier (deploy/ compose, postgres)
 * docker compose -f ../deploy/docker-compose.yml up -d postgres
 * # 2) Solution server (seeds the bootstrap admin/admin account)
 * $env:DATABASE_URL = "postgresql://probe:probe@localhost:5432/probe_solution"
 * $env:JWT_SECRET = "<at least 32 bytes>"
 * # The software package upload success path (sw-packages.spec.ts) needs the E2E fixture
 * # public key; its private key is in that spec, for tests only. With any other key only
 * # the success path skips itself.
 * $env:OTA_PUBLIC_KEY = "032fcd2723f63c50d7d2838bdfb7030369b4832952e802d6b3e9c02d7e49a5d4"
 * cargo run -p probe-solution-server --bin solution-serve-test --features test-support,insecure-plaintext
 * # 3) E2E
 * npm run e2e
 * ```
 *
 * **Run `solution-serve-test`, not `solution-serve`.** Four product delete rules (soft delete
 * for users, single-live protection for promoted solutions, label `RESTRICT` for organizations
 * and backgrounds, immutable approved packs) mean a spec cannot remove what it created through
 * the public API. The `cleanup` fixture in `e2e/fixtures.ts` uses a force-delete path that
 * exists only in `solution-serve-test`. Against the shipping binary `auth.setup.ts` stops the
 * whole suite, which beats quietly polluting the dev database.
 *
 * Tests log in as the bootstrap admin/admin; if BOOTSTRAP_ADMIN_* was changed, override with
 * E2E_ADMIN_USERNAME / E2E_ADMIN_PASSWORD.
 *
 * **Beside a running stack.** The stack holds Solution 8080, vite 5173 and the dev database,
 * and `reuseExistingServer` would drive its vite. Give the e2e server its own ports, database
 * and storage (BIND_ADDR 127.0.0.1:8180, SOLUTION_AGENT_GRPC_ADDR / SOLUTION_FLEET_GRPC_ADDR
 * 27520 / 27521, DATABASE_URL .../probe_solution_e2e, OTA_STORAGE_ROOT / MAP_STORAGE_ROOT under
 * storages/e2e/), then:
 *
 * ```powershell
 * $env:E2E_VITE_PORT = "5273"
 * $env:VITE_API_PROXY_TARGET = "http://localhost:8180"
 * npm run e2e
 * ```
 *
 * A non-default E2E_VITE_PORT without VITE_API_PROXY_TARGET is refused: the new vite would
 * still proxy to 8080 and write fixtures into the stack's database.
 *
 * The vite this config starts builds the console with the e2e fleet address (`FLEET_WS_URL`,
 * where nothing listens) in place of the stack's fleet on 8081, so requests a spec does not
 * stub fail at once instead of reaching that fleet. A vite reused from elsewhere keeps its own.
 */
if (process.env.E2E_VITE_PORT && !process.env.VITE_API_PROXY_TARGET) {
  throw new Error(
    'E2E_VITE_PORT is set but VITE_API_PROXY_TARGET is not; the e2e vite would proxy to the ' +
      "stack's Solution server (8080). Point VITE_API_PROXY_TARGET at the e2e server.",
  );
}

export default defineConfig({
  testDir: './e2e',
  fullyParallel: false,
  // **One worker.** The suite shares one real server and every file uses fixed-name fixtures
  // on purpose, for determinism. With two workers a full run once broke the retired-solution
  // delete in `solutions.spec`, while that file alone and the full run with `--workers=1` passed;
  // the overlapping file was never identified. Live switching is per `map_id` (ADR-022), so two
  // files on different maps do not displace each other's live. Playwright has no cross-file
  // mutual exclusion (`fullyParallel: false` only serialises tests **within** a file), so the
  // worker count is one. The cost is run time (1.1 min to 5.9 min); what it buys is a
  // reproducible verdict.
  workers: 1,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['github'], ['list']] : 'list',
  timeout: 60_000,
  // The first route transform in vite dev (thousands of modules) can exceed 5 s.
  expect: { timeout: 15_000 },
  use: {
    baseURL: E2E_BASE_URL,
    // The specs find things by their Korean texts, and the console opens in the browser's language.
    locale: 'ko-KR',
    // Kept of a failure only. A spec that fails once in many runs leaves nothing else to tell a
    // request that was not answered from a press that did not land.
    trace: { mode: 'retain-on-failure', screenshots: false },
  },
  // Login happens once in the setup project; specs start from the stored session. Then seed
  // guarantees fixed demo data, so read-only specs and visual checks do not rely on dev data that
  // happens to be there.
  projects: [
    { name: 'setup', testMatch: /auth\.setup\.ts/ },
    { name: 'seed', testMatch: /seed\.setup\.ts/, dependencies: ['setup'] },
    {
      name: 'chromium',
      use: { ...devices['Desktop Chrome'], storageState: STORAGE_STATE },
      dependencies: ['seed'],
      testMatch: /.*\.spec\.ts/,
    },
  ],
  webServer: {
    // strictPort: a taken port fails at once instead of vite moving to a port nobody waits on.
    command: `npm run dev -- --port ${E2E_VITE_PORT} --strictPort`,
    url: E2E_BASE_URL,
    reuseExistingServer: !process.env.CI,
    timeout: 60_000,
    env: { ...process.env, VITE_FLEET_WS_URL: FLEET_WS_URL },
  },
});

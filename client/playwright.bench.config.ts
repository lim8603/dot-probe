import { defineConfig, devices } from '@playwright/test';

/**
 * Console bench: replays a recorded fleet stream into the production build and saves what each
 * frame cost (the `?perf` meter's report). Not part of `npm run e2e`.
 *
 * Needs the Solution server running (login and the live solution list are real; the fleet socket is
 * replayed and the fleet's REST answered) and a recording made by `deploy/drills/fleet_frames_from_redis.py`:
 *
 * ```powershell
 * $env:BENCH_FRAMES = "..\storages\bench\frames.jsonl"
 * $env:BENCH_LIVE = "BATT-300"   # floor to pick; omit for the first
 * $env:BENCH_SECONDS = "600"
 * npm run bench
 * ```
 *
 * Against a fleet that is really serving (a drill stack), nothing is replayed: the console connects
 * to the fleet of the floor it picks, and the Solution server is the stack's.
 *
 * ```powershell
 * $env:BENCH_LIVE_FLEET = "1"
 * $env:BENCH_LIVE = "BATT-50"
 * $env:VITE_API_PROXY_TARGET = "http://127.0.0.1:8080"
 * $env:E2E_ADMIN_USERNAME = "..."; $env:E2E_ADMIN_PASSWORD = "..."
 * npm run bench
 * ```
 *
 * The build under test is `vite preview` on 4173, built first; a server already on that port is
 * reused, so rebuild after changing the client. Headless Chromium runs with `--expose-gc` so the
 * bench can read the heap after a full collection rather than with garbage still in it.
 */
export default defineConfig({
  testDir: './bench',
  testMatch: /.*\.bench\.ts/,
  fullyParallel: false,
  workers: 1,
  retries: 0,
  reporter: 'list',
  // The run's own length decides; the spec sets its timeout from BENCH_SECONDS.
  timeout: 0,
  use: {
    ...devices['Desktop Chrome'],
    baseURL: process.env.BENCH_BASE_URL ?? 'http://localhost:4173',
    viewport: { width: 1920, height: 1080 },
    // The sign-in helper reads Korean, and the console opens in the browser's language.
    locale: 'ko-KR',
    // Without precise memory info Chromium rounds and caches `performance.memory`, so every heap
    // reading of a run came back the same.
    launchOptions: { args: ['--js-flags=--expose-gc', '--enable-precise-memory-info'] },
  },
  webServer: process.env.BENCH_BASE_URL
    ? undefined
    : {
        command: 'npm run build && npx vite preview --port 4173 --strictPort',
        url: 'http://localhost:4173',
        reuseExistingServer: true,
        timeout: 300_000,
      },
});

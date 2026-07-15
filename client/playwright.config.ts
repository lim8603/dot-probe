import { defineConfig, devices } from '@playwright/test';

/**
 * 실서버 브라우저 E2E (TASK-058B — 058A 이월).
 *
 * vite dev 서버는 이 설정이 직접 띄우지만(webServer), **Solution 서버는 미리
 * 떠 있어야 한다**:
 *
 * ```powershell
 * # 1) 데이터티어 (deploy/ compose — postgres)
 * docker compose -f ../deploy/docker-compose.yml up -d postgres
 * # 2) Solution 서버 (부트스트랩 admin/admin 자동 시드)
 * $env:DATABASE_URL = "postgresql://probe:probe@localhost:5432/probe_solution"
 * $env:JWT_SECRET = "<32바이트 이상>"
 * $env:OTA_PUBLIC_KEY = "<64 hex>"
 * cargo run -p probe-solution-server --bin serve
 * # 3) E2E
 * npm run e2e
 * ```
 *
 * 테스트는 부트스트랩 admin/admin 로그인을 전제한다 (BOOTSTRAP_ADMIN_* 로
 * 바꿨다면 E2E_ADMIN_USERNAME/E2E_ADMIN_PASSWORD 로 오버라이드).
 */
export default defineConfig({
  testDir: './e2e',
  fullyParallel: false,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['github'], ['list']] : 'list',
  timeout: 60_000,
  // vite dev 첫 라우트 트랜스폼(수천 모듈)이 5초를 넘길 수 있어 여유를 둔다.
  expect: { timeout: 15_000 },
  use: {
    baseURL: 'http://localhost:5173',
    trace: 'on-first-retry',
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
  webServer: {
    command: 'npm run dev',
    url: 'http://localhost:5173',
    reuseExistingServer: !process.env.CI,
    timeout: 60_000,
  },
});

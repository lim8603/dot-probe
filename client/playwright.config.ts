import { defineConfig, devices } from '@playwright/test';
import { STORAGE_STATE } from './e2e/helpers';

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
 * # SW 패키지 업로드 성공 경로(sw-packages.spec.ts)까지 돌리려면 E2E 픽스처
 * # 공개키를 써야 한다(쌍인 개인키는 해당 spec 에 포함 — 테스트 전용).
 * # 다른 키면 성공 경로만 자동 skip 된다.
 * $env:OTA_PUBLIC_KEY = "032fcd2723f63c50d7d2838bdfb7030369b4832952e802d6b3e9c02d7e49a5d4"
 * cargo run -p probe-solution-server --bin solution-serve-test --features test-support,insecure-plaintext
 * # 3) E2E
 * npm run e2e
 * ```
 *
 * **`solution-serve` 가 아니라 `solution-serve-test` 다 (#113, 이월 A3).** 제품의
 * 삭제 규칙 네 가지 — 논리삭제(사용자) · 단일 라이브 보호(승격 솔루션) · 라벨
 * `RESTRICT`(조직·배경) · 승인 팩 불변 — 때문에 spec 이 공개 API 로는 자기가
 * 만든 것을 치울 수 없다. `solution-serve-test` 에만 있는 강제 삭제 경로로
 * `e2e/fixtures.ts` 의 `cleanup` 픽스처가 뒷정리를 한다. 출하 바이너리
 * (`solution-serve`)로 띄우면
 * `auth.setup.ts` 가 **스위트 전체를 세운다** — 조용히 개발 DB 를 오염시키는
 * 것보다 낫다.
 *
 * 테스트는 부트스트랩 admin/admin 로그인을 전제한다 (BOOTSTRAP_ADMIN_* 로
 * 바꿨다면 E2E_ADMIN_USERNAME/E2E_ADMIN_PASSWORD 로 오버라이드).
 */
export default defineConfig({
  testDir: './e2e',
  fullyParallel: false,
  // **워커 하나다.** 이 스위트는 실서버 하나를 공유하고 파일마다 **고정 이름 픽스처**를
  // 쓴다(A9 — 결정론을 위해 일부러 고정했다). #208 에서 판정이 워커 수에 달려 있는 것을
  // 봤다: 2 워커 전체 실행에서 `solutions.spec` 의 은퇴 솔루션 삭제가 한 번 깨졌고,
  // 같은 파일 단독 실행과 `--workers=1` 전체는 통과했다. **무엇과 겹쳤는지는 특정하지
  // 못했다** — 라이브 스위칭은 `map_id` 별이라(ADR-022 · `switch_live`) 맵이 다른 두
  // 파일이 서로의 라이브를 밀어내지는 않는다. 파일 간 상호 배제 장치는 Playwright 에
  // 없으므로(`fullyParallel: false` 는 파일 **안**만 직렬로 만든다) 워커를 하나로 둔다.
  // 대가는 실행 시간(1.1분 → 5.9분)이고, 그 값으로 사는 것은 **재현되는 판정**이다.
  workers: 1,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['github'], ['list']] : 'list',
  timeout: 60_000,
  // vite dev 첫 라우트 트랜스폼(수천 모듈)이 5초를 넘길 수 있어 여유를 둔다.
  expect: { timeout: 15_000 },
  use: {
    baseURL: 'http://localhost:5173',
    trace: 'on-first-retry',
  },
  // 로그인은 setup 프로젝트에서 1회만 — spec 은 저장된 세션으로 시작한다 (#093).
  // 이어서 seed 가 고정 데모 데이터를 보장한다 (#115, 이월 A9) — 읽기 spec 과
  // 브라우저 육안 대조가 "우연히 거기 있는" 개발 데이터에 서지 않게 한다.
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
    command: 'npm run dev',
    url: 'http://localhost:5173',
    reuseExistingServer: !process.env.CI,
    timeout: 60_000,
  },
});

import { fileURLToPath } from 'node:url';
import { expect, type APIRequestContext, type Page } from '@playwright/test';

/**
 * 실서버 E2E 공용 헬퍼 (TASK-058C — 3번째 spec 등장으로 추출, 058B 이월).
 *
 * 전제: Solution 서버(:8080)가 postgres 와 함께 떠 있고(부트스트랩 admin/admin
 * 자동 시드), vite dev(:5173)가 /api 를 프록시한다 — playwright.config.ts 참조.
 * UI 텍스트는 기본 언어(ko) 기준.
 */

export const ADMIN_USER = process.env.E2E_ADMIN_USERNAME ?? 'admin';
export const ADMIN_PASS = process.env.E2E_ADMIN_PASSWORD ?? 'admin';
/**
 * 부트스트랩 Developer 자리(#140) — admin 과 **함께** 시드된다. Administrator 는 Developer 를
 * 만들 수 없으므로(역할 포함 관계의 위) Developer 전용 경로의 스펙은 이 자리로 들어간다.
 */
export const DEVELOPER_USER = process.env.E2E_DEVELOPER_USERNAME ?? 'developer';
export const DEVELOPER_PASS = process.env.E2E_DEVELOPER_PASSWORD ?? 'developer';

/**
 * auth.setup.ts 가 저장하고 chromium 프로젝트가 물려받는 로그인 세션 (#093).
 * cwd 가 아니라 이 모듈 기준 절대 경로로 고정한다 — Playwright 는 이 값을
 * 쓰기/읽기 모두 cwd 로 해석하므로, 상대 경로면 client/ 밖에서 실행할 때
 * 토큰 파일이 gitignore(client/e2e/.auth/) 밖에 생긴다(#093 Sage 리뷰).
 */
export const STORAGE_STATE = fileURLToPath(new URL('.auth/admin.json', import.meta.url));

/** UI 로그인 — 빈 세션(`storageState` 를 비운 블록)에서 그 계정으로 들어간다. */
export async function loginAs(page: Page, username: string, password: string) {
  await page.goto('/login');
  await page.getByLabel('아이디').fill(username);
  await page.getByLabel('비밀번호', { exact: true }).fill(password);
  await page.getByRole('button', { name: '로그인', exact: true }).click();
  await page.waitForURL('**/fleet');
}

/** UI 로그인 — auth.setup.ts 전용. spec 은 저장된 storageState 로 바로 시작한다. */
export async function loginAsAdmin(page: Page) {
  await loginAs(page, ADMIN_USER, ADMIN_PASS);
}

/** 그 계정의 API 토큰 — 실패는 `null`(계정이 없는 DB 를 스펙이 skip 으로 가를 수 있게). */
export async function apiTokenAs(
  request: APIRequestContext,
  username: string,
  password: string,
): Promise<string | null> {
  const res = await request.post('/api/v1/auth/login', { data: { username, password } });
  if (!res.ok()) return null;
  return ((await res.json()) as { access_token: string }).access_token;
}

export async function apiToken(request: APIRequestContext): Promise<string> {
  const token = await apiTokenAs(request, ADMIN_USER, ADMIN_PASS);
  expect(token, 'admin API login').not.toBeNull();
  return token!;
}

/** 셀 텍스트가 정확히 일치하는 DataGrid 행 — 부분일치('admin' ⊂ 'smoke-admin')를 배제한다. */
export function rowByName(page: Page, name: string) {
  return page
    .getByRole('row')
    .filter({ has: page.getByRole('gridcell', { name, exact: true }) });
}

/**
 * 도구를 누른 뒤 힌트 문구 전환까지 기다린다 — 영역 도구와 같은 이유(부착 전
 * 클릭 유실 방지).
 */
export async function selectTool(page: Page, name: string, hint: string): Promise<void> {
  await page.getByRole('button', { name, exact: true }).click();
  await expect(page.getByText(hint)).toBeVisible();
}

/**
 * 그 화면 좌표에서 맵이 노드를 **히트테스트로 집을 수 있을 때까지** 기다린다.
 *
 * 레이어 카운트(`nodes-layer-count`)는 React 상태라 맵이 그 피처를 아직 한 번도
 * 그리지 않은 시점에 이미 올라간다. OL 의 `forEachFeatureAtPixel` 은 **렌더된
 * 프레임**을 읽으므로, 카운트만 보고 곧바로 클릭하면 사람은 절대 못 낼 속도로
 * 빈 프레임을 찍는다 — 포트 도구가 노드를 못 찾아 조용히 아무 일도 안 한다
 * (#132 실측). 사람의 손보다 빠른 것은 테스트뿐이므로 제품이 아니라 여기서 맞춘다.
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
      { message: '맵이 그 좌표에서 노드를 집을 수 있어야 한다' },
    )
    .toBe(true);
}

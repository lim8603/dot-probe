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
 * auth.setup.ts 가 저장하고 chromium 프로젝트가 물려받는 로그인 세션 (#093).
 * cwd 가 아니라 이 모듈 기준 절대 경로로 고정한다 — Playwright 는 이 값을
 * 쓰기/읽기 모두 cwd 로 해석하므로, 상대 경로면 client/ 밖에서 실행할 때
 * 토큰 파일이 gitignore(client/e2e/.auth/) 밖에 생긴다(#093 Sage 리뷰).
 */
export const STORAGE_STATE = fileURLToPath(new URL('.auth/admin.json', import.meta.url));

/** UI 로그인 — auth.setup.ts 전용. spec 은 저장된 storageState 로 바로 시작한다. */
export async function loginAsAdmin(page: Page) {
  await page.goto('/login');
  await page.getByLabel('이메일 또는 사번').fill(ADMIN_USER);
  await page.getByLabel('비밀번호', { exact: true }).fill(ADMIN_PASS);
  await page.getByRole('button', { name: '로그인', exact: true }).click();
  await page.waitForURL('**/fleet');
}

export async function apiToken(request: APIRequestContext): Promise<string> {
  const res = await request.post('/api/v1/auth/login', {
    data: { username: ADMIN_USER, password: ADMIN_PASS },
  });
  expect(res.ok(), `admin API login (${res.status()})`).toBeTruthy();
  const body = (await res.json()) as { access_token: string };
  return body.access_token;
}

/** 셀 텍스트가 정확히 일치하는 DataGrid 행 — 부분일치('admin' ⊂ 'smoke-admin')를 배제한다. */
export function rowByName(page: Page, name: string) {
  return page
    .getByRole('row')
    .filter({ has: page.getByRole('gridcell', { name, exact: true }) });
}

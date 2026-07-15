import { expect, test, type APIRequestContext, type Page } from '@playwright/test';

/**
 * 사용자 관리 실서버 E2E (TASK-058B — 058A 이월분).
 *
 * 전제: Solution 서버(:8080)가 postgres 와 함께 떠 있고(부트스트랩 admin/admin
 * 자동 시드), vite dev(:5173)가 /api 를 프록시한다 — playwright.config.ts 참조.
 *
 * 커버 흐름: 로그인 → 사용자 CRUD → 동시 수정 412 충돌(배너→재조회→재저장) →
 * 삭제 → 상태 필터(논리삭제 조회) → 예약 사용자명 거부 → 자기 계정 삭제 가드.
 * UI 텍스트는 기본 언어(ko) 기준.
 */

const ADMIN_USER = process.env.E2E_ADMIN_USERNAME ?? 'admin';
const ADMIN_PASS = process.env.E2E_ADMIN_PASSWORD ?? 'admin';

async function loginAsAdmin(page: Page) {
  await page.goto('/login');
  await page.getByLabel('이메일 또는 사번').fill(ADMIN_USER);
  await page.getByLabel('비밀번호', { exact: true }).fill(ADMIN_PASS);
  await page.getByRole('button', { name: '로그인', exact: true }).click();
  await page.waitForURL('**/fleet');
}

async function apiToken(request: APIRequestContext): Promise<string> {
  const res = await request.post('/api/v1/auth/login', {
    data: { username: ADMIN_USER, password: ADMIN_PASS },
  });
  expect(res.ok(), `admin API login (${res.status()})`).toBeTruthy();
  const body = (await res.json()) as { access_token: string };
  return body.access_token;
}

/** 사용자명 셀이 정확히 일치하는 DataGrid 행 — 부분일치('admin' ⊂ 'smoke-admin')를 배제한다. */
function rowByName(page: Page, username: string) {
  return page
    .getByRole('row')
    .filter({ has: page.getByRole('gridcell', { name: username, exact: true }) });
}

async function searchUsername(page: Page, username: string) {
  const search = page.getByPlaceholder('사용자명으로 검색…');
  await search.fill(username);
}

test('사용자 CRUD + 412 충돌 + 논리삭제 흐름', async ({ page, request }) => {
  const username = `e2e-${Date.now()}`;
  await loginAsAdmin(page);
  await page.goto('/master/users');
  await expect(page.getByRole('heading', { name: '사용자' })).toBeVisible();

  // ── 생성 ──────────────────────────────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('사용자 추가')).toBeVisible();
  await dialog.getByLabel('사용자명').fill(username);
  await dialog.getByLabel('비밀번호').fill('e2e-password');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(page.getByText('생성되었습니다.')).toBeVisible();

  // 목록에서 검색으로 확인 (기본 필터 = 활성).
  await searchUsername(page, username);
  await expect(rowByName(page, username)).toBeVisible();

  // ── 편집 + 412 충돌 ───────────────────────────────────────────────────
  await rowByName(page, username).getByRole('button', { name: '편집' }).click();
  await expect(dialog.getByText('사용자 편집')).toBeVisible();

  // 다이얼로그가 열린 사이 다른 세션(API)이 같은 사용자를 먼저 수정한다.
  const token = await apiToken(request);
  const auth = { Authorization: `Bearer ${token}` };
  const listRes = await request.get(
    `/api/v1/users?filter[username]=${encodeURIComponent(username)}`,
    { headers: auth },
  );
  const listed = (await listRes.json()) as { items: Array<{ id: string }> };
  expect(listed.items.length).toBe(1);
  const userId = listed.items[0].id;
  const getRes = await request.get(`/api/v1/users/${userId}`, { headers: auth });
  const etag = getRes.headers()['etag'];
  expect(etag, 'user GET returns an ETag').toBeTruthy();
  const putRes = await request.put(`/api/v1/users/${userId}`, {
    headers: { ...auth, 'If-Match': etag },
    data: { username, role: 'Manager' },
  });
  expect(putRes.status(), 'concurrent PUT succeeds').toBe(200);

  // 이제 스테일 ETag 로 저장 → 충돌 배너.
  await dialog.getByRole('combobox', { name: '역할' }).click();
  await page.getByRole('option', { name: '매니저' }).click();
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog.getByText('다른 사용자가 이 항목을 먼저 수정했습니다')).toBeVisible();

  // 최신 내용 재조회 → 배너 소멸 → 재저장 성공.
  await dialog.getByRole('button', { name: '최신 내용 다시 불러오기' }).click();
  await expect(
    dialog.getByText('다른 사용자가 이 항목을 먼저 수정했습니다'),
  ).toBeHidden();
  await dialog.getByRole('combobox', { name: '역할' }).click();
  await page.getByRole('option', { name: '개발자' }).click();
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(page.getByText('저장되었습니다.')).toBeVisible();
  await expect(rowByName(page, username).getByText('개발자')).toBeVisible();

  // ── 논리삭제 + 상태 필터 ──────────────────────────────────────────────
  await rowByName(page, username).getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('삭제 확인')).toBeVisible();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('삭제되었습니다.')).toBeVisible();
  // 기본(활성) 필터에서는 사라진다.
  await expect(rowByName(page, username)).toHaveCount(0);
  // 상태 필터 '삭제됨' 으로 전환하면 논리삭제된 행이 보인다.
  await page.getByRole('combobox', { name: '상태' }).click();
  await page.getByRole('option', { name: '삭제됨' }).click();
  await expect(rowByName(page, username)).toBeVisible();
  await expect(rowByName(page, username).getByText('삭제됨')).toBeVisible();
});

test('예약 사용자명은 폼에서 거부된다', async ({ page }) => {
  await loginAsAdmin(page);
  await page.goto('/master/users');
  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('사용자명').fill('administrator');
  await dialog.getByLabel('비밀번호').fill('e2e-password');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog.getByText(/예약된 이름/)).toBeVisible();
  await dialog.getByRole('button', { name: '취소' }).click();
});

test('자기 계정 행의 삭제 아이콘은 비활성', async ({ page }) => {
  await loginAsAdmin(page);
  await page.goto('/master/users');
  await searchUsername(page, ADMIN_USER);
  const adminRow = rowByName(page, ADMIN_USER);
  await expect(adminRow).toBeVisible();
  await expect(adminRow.getByRole('button', { name: '삭제' })).toBeDisabled();
  await expect(adminRow.getByRole('button', { name: '편집' })).toBeEnabled();
});

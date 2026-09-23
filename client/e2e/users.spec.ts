import { type Page } from '@playwright/test';
import { ADMIN_USER, apiToken, rowByName } from './helpers';
import { expect, test } from './fixtures';

/**
 * 사용자 관리 실서버 E2E (TASK-058B — 058A 이월분).
 * 전제/헬퍼 = ./helpers.ts, 뒷정리 = ./fixtures.ts (#113).
 *
 * 커버 흐름: 로그인 → 사용자 CRUD → 동시 수정 412 충돌(배너→재조회→재저장) →
 * 삭제 → 상태 필터(논리삭제 조회) → 예약 사용자명 거부 → 자기 계정 삭제 가드.
 *
 * 정리 노트: 사용자 삭제는 **논리삭제**다(BR-SOL-05 — 사용자명이 계속 점유되어야
 * 재등록을 막는다). 이 spec 의 마지막 단계가 그 성질을 검증하므로, 정리는 제품
 * 경로가 아니라 `cleanup` 픽스처의 강제 삭제로만 가능하다. 그동안 논리삭제 행이
 * 계속 쌓여 #109 시점 사용자 439건이었다.
 */

async function searchUsername(page: Page, username: string) {
  const search = page.getByPlaceholder('사용자명으로 검색…');
  await search.fill(username);
}

/**
 * 사용자 폼의 조직은 필수다(ADR-030). 이름으로 고르기 위해 활성 조직 하나를
 * 미리 확보한다 — 위치(nth)로 고르면 선택지 순서가 바뀌는 순간 조용히
 * "미지정"을 눌러 저장이 막힌다.
 */
async function firstActiveOrganizationName(request: Parameters<typeof apiToken>[0]) {
  const token = await apiToken(request);
  const res = await request.get('/api/v1/organizations?page=0&page_size=50&sort=name:asc', {
    headers: { Authorization: `Bearer ${token}` },
  });
  const body = (await res.json()) as { items: Array<{ name: string; state: string }> };
  const active = body.items.find((o) => o.state === 'Active');
  expect(active, '활성 조직이 최소 하나 있어야 사용자 폼을 채울 수 있다').toBeTruthy();
  return active!.name;
}

test('사용자 CRUD + 412 충돌 + 논리삭제 흐름', async ({ page, request, cleanup }) => {
  const username = 'e2e-user';
  // 논리삭제로 끝나는 시나리오라 제품 경로로는 절대 사라지지 않는다.
  cleanup.track('users', username);
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  await cleanup.reclaim();
  const orgName = await firstActiveOrganizationName(request);
  await page.goto('/master/users');
  await expect(page.getByRole('heading', { name: '사용자', exact: true })).toBeVisible();

  // ── 생성 ──────────────────────────────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('사용자 추가')).toBeVisible();
  await dialog.getByLabel('사용자명').fill(username);
  await dialog.getByLabel('비밀번호').fill('e2e-password');
  // 조직은 사용자 폼에서 필수다(ADR-030) — 스키마는 nullable 이지만 이 화면의
  // 운영 정책이라, 고르지 않으면 저장이 막힌다.
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: orgName }).click();
  // 고른 값이 실제로 폼에 들어갔는지 확인한다 — 메뉴가 닫히기만 하고 값이
  // 비어 있으면 저장은 조용히 "미지정"으로 나간다.
  await expect(dialog.getByRole('combobox', { name: '조직' })).toHaveText(orgName);
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(page.getByText('생성되었습니다.')).toBeVisible();

  // 목록에서 검색으로 확인 (기본 필터 = 활성).
  await searchUsername(page, username);
  await expect(rowByName(page, username)).toBeVisible();

  // ── 편집(카드 인라인 · TASK-180 S9) + 412 충돌 ───────────────────────
  // 편집 다이얼로그는 없다(규칙 13) — 행을 골라 카드 「편집」이 연락처 · 역할 · 조직을 푼다.
  await rowByName(page, username).getByRole('gridcell', { name: username, exact: true }).click();
  await expect(page.getByRole('heading', { name: username })).toBeVisible();
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  await expect(page.getByText('역할을 바꾸면 권한 표가 함께 바뀝니다')).toBeVisible();

  // 카드가 열린 사이 다른 세션(API)이 같은 사용자를 먼저 수정한다.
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
  // PUT 은 전체 교체다(`coding_convention` §PUT 의미론) — 조직을 빼고 보내면
  // 라벨이 지워진다. 여기서 지워지면 카드가 재조회한 뒤 필수 검증에 걸려,
  // **충돌 흐름이 아니라 빈 조직** 때문에 저장이 막힌다.
  const current = (await getRes.json()) as { organization_id: string | null };
  const putRes = await request.put(`/api/v1/users/${userId}`, {
    headers: { ...auth, 'If-Match': etag },
    data: { username, role: 'Manager', organization_id: current.organization_id },
  });
  expect(putRes.status(), 'concurrent PUT succeeds').toBe(200);

  // 이제 스테일 상태로 저장 → 충돌 토스트 · 초안은 버려지고 카드가 최신을 다시 읽는다.
  await page.getByRole('radio', { name: '매니저' }).click();
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByText('다른 사용자가 이 항목을 먼저 수정했습니다')).toBeVisible();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await expect(rowByName(page, username).getByText('매니저')).toBeVisible();

  // 다시 「편집」 → 재저장 성공. 역할 부여는 자기 등급 이하만(Master #189) — 관리자
  // 세션이라 「개발자」 칩은 점선 + 「잠김」(#192).
  await page.getByTestId('detail-edit').click();
  await expect(page.getByRole('radio', { name: /개발자/ })).toHaveAttribute('aria-disabled', 'true');
  await expect(page.getByRole('radio', { name: /개발자/ })).toContainText('잠김');
  await page.getByRole('radio', { name: '오퍼레이터' }).click();
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByText('저장되었습니다.')).toBeVisible();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await expect(rowByName(page, username).getByText('오퍼레이터')).toBeVisible();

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
  await page.goto('/master/users');
  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('사용자명').fill('administrator');
  await dialog.getByLabel('비밀번호').fill('e2e-password');
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog.getByText(/예약된 이름/)).toBeVisible();
  await dialog.getByRole('button', { name: '취소' }).click();
});

test('자기 계정 행의 삭제 아이콘은 비활성', async ({ page }) => {
  await page.goto('/master/users');
  await searchUsername(page, ADMIN_USER);
  const adminRow = rowByName(page, ADMIN_USER);
  await expect(adminRow).toBeVisible();
  await expect(adminRow.getByRole('button', { name: '삭제' })).toBeDisabled();
  // 편집은 행이 아니라 카드다(S9) — 자기 계정은 손이 닿으므로 「편집」이 선다.
  await expect(adminRow.getByRole('button', { name: '편집' })).toHaveCount(0);
  await adminRow.getByRole('gridcell', { name: ADMIN_USER, exact: true }).click();
  await expect(page.getByTestId('detail-edit')).toBeVisible();
});

/**
 * 계약 부재 항목의 `*` 표식 (#113, 이월 A8).
 *
 * 이 표식은 **조용히 사라진다** — 누가 속성 배열에서 한 줄을 지워도 화면은
 * 멀쩡히 그려지고 다른 테스트는 전부 통과한다. 그러면 "왜 이 값이 없지"를
 * 다음 사람이 처음부터 다시 조사하게 되고, 그게 A8 이 없애려던 비용이다.
 * 그래서 개수와 범례를 기하가 아니라 존재로 못 박는다.
 */
test('계약에 없는 항목은 사라지지 않고 * 로 표시된다', async ({ page }) => {
  await page.goto('/master/users');
  await searchUsername(page, ADMIN_USER);
  await rowByName(page, ADMIN_USER).getByRole('gridcell', { name: ADMIN_USER, exact: true }).click();

  // 시안에 있으나 계약에 없는 것은 이제 1종 — 최근 로그인. 표시명·이메일은
  // 2차 시안이 걷었고(메일 없음), 연락처는 #188 계약 · #189 화면으로 찼다.
  await expect(page.locator('[data-attr-pending]')).toHaveCount(1);
  // 값 자리가 비어 있지 않다 — 별표만으로는 낭독기가 뜻을 못 읽는다.
  await expect(page.locator('[data-attr-pending]').first()).toContainText('계약 준비 중');
  // 범례는 격자당 한 번.
  await expect(page.getByText('* 표시 항목은', { exact: false })).toHaveCount(1);

  // 별표는 **장식**이라 접근성 트리에서 빠져 있어야 한다. 뜻은 값과 범례가
  // 지고, 별표는 격자를 훑을 때의 시각적 축약일 뿐이다 — 접근성 이름에 섞이면
  // 이름으로 항목을 찾는 코드가 어긋난다(#111 서브라인 사고와 같은 클래스).
  const marker = page.locator('[data-attr-pending] [aria-hidden="true"]').first();
  await expect(marker).toHaveText('*');
});

/**
 * TASK-176 사용자 슬라이스 (#189, 디자인 A 시안 `UserMasterDetail`): 연락처 ·
 * 비밀번호 변경 · 계정 잠금/해제 · 사용자 이력. 서버 계약은 #188 (`contact` ·
 * `PUT /users/{id}/password` · `PUT /users/{id}/lock` · `GET /users/{id}/activities`).
 *
 * 이력은 **그 계정이 한 일**이다 — 관리자가 비밀번호를 바꾼 것은 관리자의 이력이고,
 * 이 계정의 이력에는 API 로 직접 로그인한 성공/실패 두 행이 선다.
 */
test('연락처 · 비밀번호 변경 · 잠금 토글 · 이력', async ({ page, request, cleanup }) => {
  const username = 'e2e-user-account';
  cleanup.track('users', username);
  await cleanup.reclaim();
  const orgName = await firstActiveOrganizationName(request);
  await page.goto('/master/users');

  // ── 생성(연락처 포함) ─────────────────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('사용자명').fill(username);
  await dialog.getByLabel('연락처').fill('내선 1234');
  await dialog.getByLabel('비밀번호').fill('e2e-password');
  await dialog.getByLabel('조직').click();
  await page.getByRole('option', { name: orgName }).click();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(page.getByText('생성되었습니다.')).toBeVisible();

  await searchUsername(page, username);
  await rowByName(page, username).getByRole('gridcell', { name: username, exact: true }).click();
  await expect(page.getByRole('heading', { name: username })).toBeVisible();
  await expect(page.getByText('내선 1234')).toBeVisible();
  await expect(page.locator('[data-attr-pending]')).toHaveCount(1);

  // ── 비밀번호 변경: 불일치 → 거부, 일치 → 새 비밀번호로만 로그인된다 ───────
  await page.getByRole('button', { name: '비밀번호 변경' }).click();
  const pwDialog = page.getByRole('dialog');
  // 필수 라벨에는 `*` 가 붙어 라벨 텍스트 정확 일치가 어긋난다 — 접근성 이름으로 찾는다.
  const newPassword = pwDialog.getByRole('textbox', { name: '새 비밀번호', exact: true });
  const confirmPassword = pwDialog.getByRole('textbox', { name: '새 비밀번호 확인', exact: true });
  await newPassword.fill('e2e-new-password');
  await confirmPassword.fill('e2e-new-password-x');
  await pwDialog.getByRole('button', { name: '변경' }).click();
  await expect(pwDialog.getByText('두 값이 다릅니다')).toBeVisible();
  await confirmPassword.fill('e2e-new-password');
  await pwDialog.getByRole('button', { name: '변경' }).click();
  await expect(page.getByText('비밀번호를 변경했습니다.')).toBeVisible();

  const oldLogin = await request.post('/api/v1/auth/login', {
    data: { username, password: 'e2e-password' },
  });
  expect(oldLogin.ok(), '옛 비밀번호는 거부된다').toBeFalsy();
  const newLogin = await request.post('/api/v1/auth/login', {
    data: { username, password: 'e2e-new-password' },
  });
  expect(newLogin.status(), '새 비밀번호로 로그인').toBe(200);

  // ── 잠금 → 로그인 423 → 해제 ─────────────────────────────────────────
  await page.getByRole('button', { name: '계정 잠금' }).click();
  await expect(page.getByText('계정을 잠갔습니다.')).toBeVisible();
  await expect(page.getByRole('button', { name: '잠금 해제' })).toBeVisible();
  const lockedLogin = await request.post('/api/v1/auth/login', {
    data: { username, password: 'e2e-new-password' },
  });
  expect(lockedLogin.status(), '잠긴 계정은 423').toBe(423);
  await page.getByRole('button', { name: '잠금 해제' }).click();
  await expect(page.getByText('잠금을 해제했습니다.')).toBeVisible();
  await expect(page.getByRole('button', { name: '계정 잠금' })).toBeVisible();

  // ── 이력: 「로그인」 구분에 성공 1 · 실패 1 이 선다 ────────────────────
  const activity = page.getByTestId('user-activity');
  await activity.getByRole('group').getByRole('button', { name: '로그인' }).click();
  await expect(activity.getByText('로그인 실패')).toBeVisible();
  await expect(activity.getByRole('cell', { name: '실패', exact: true })).toBeVisible();
  await expect(activity.getByRole('cell', { name: '성공', exact: true }).first()).toBeVisible();
  // 「권한」 구분에는 아직 아무것도 없다 — 빈 상태 문구가 자리를 지킨다.
  await activity.getByRole('group').getByRole('button', { name: '권한' }).click();
  await expect(activity.getByText('해당 구분의 이력이 없습니다')).toBeVisible();
});

test('자기 계정은 잠글 수 없다 — 버튼 비활성', async ({ page }) => {
  await page.goto('/master/users');
  await searchUsername(page, ADMIN_USER);
  await rowByName(page, ADMIN_USER).getByRole('gridcell', { name: ADMIN_USER, exact: true }).click();
  await expect(page.getByRole('button', { name: '계정 잠금' })).toBeDisabled();
  await expect(page.getByRole('button', { name: '비밀번호 변경' })).toBeEnabled();
});

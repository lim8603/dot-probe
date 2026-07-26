import { expect, test } from '@playwright/test';
import { apiToken, rowByName } from './helpers';

/**
 * 조직 Pattern A 단일 마스터 실서버 E2E (TASK-155).
 * 전제/헬퍼 = ./helpers.ts.
 *
 * 커버 흐름: 명칭 필수 검증 → 생성(명칭·코드·연락처) → 행 등장 → 편집(명칭 변경)
 * → API 로 라벨 값 결속 확인 → 삭제 → 행 소멸.
 *
 * 성공 판정은 토스트 대신 다이얼로그 닫힘 + 행 등장/소멸로 한다(연속 생성/삭제
 * 시 토스트 겹침 strict 위반 회피 — 058D 관용구).
 */

test('조직 CRUD — 필수 검증 + 생성/편집/삭제 + 라벨 결속', async ({ page, request }) => {
  const name = `e2e-org-${Date.now()}`;
  const renamed = `${name}-renamed`;
  const code = `E2E-${Date.now()}`;
  await page.goto('/master/organizations');
  await expect(page.getByRole('heading', { name: '조직', exact: true })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // ── 명칭 필수 검증 ────────────────────────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('조직 추가')).toBeVisible();
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog.getByText('필수 항목입니다')).toBeVisible();

  // ── 생성 (명칭·코드·연락처) ───────────────────────────────────────────────
  await dialog.getByLabel('명칭').fill(name);
  await dialog.getByLabel('코드').fill(code);
  await dialog.getByLabel('연락처').fill('김현수 010-0000-0000');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();

  // ── 편집 (명칭 변경) ──────────────────────────────────────────────────────
  await rowByName(page, name).getByRole('button', { name: '편집' }).click();
  await expect(dialog.getByText('조직 편집')).toBeVisible();
  await dialog.getByLabel('명칭').fill(renamed);
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();
  await page.getByPlaceholder('이름으로 검색…').fill(renamed);
  await expect(rowByName(page, renamed)).toBeVisible();

  // ── API 확인: 라벨 값이 그대로 결속됐다 ───────────────────────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const res = await request.get(
    `/api/v1/organizations?filter[code]=${encodeURIComponent(code)}`,
    auth,
  );
  const body = (await res.json()) as {
    items: Array<{ id: string; name: string; code: string; contact: string }>;
  };
  expect(body.items.length).toBe(1);
  expect(body.items[0]).toMatchObject({
    name: renamed,
    code,
    contact: '김현수 010-0000-0000',
  });

  // ── 정리: 삭제 ────────────────────────────────────────────────────────────
  await rowByName(page, renamed).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, renamed)).toHaveCount(0);
});

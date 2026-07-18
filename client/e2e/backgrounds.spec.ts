import { expect, test } from '@playwright/test';
import { apiToken, rowByName } from './helpers';

/**
 * 배경(Map) Pattern A 얇은 카탈로그 실서버 E2E (TASK-137 후속 잔여).
 * 전제/헬퍼 = ./helpers.ts.
 *
 * 커버 흐름: 이연 안내 배너 확인 → 명칭 필수 검증 → 생성(명칭·소스 종류) → 행
 * 등장 → 편집(명칭 변경) → API 로 값 결속 확인 → 삭제 → 행 소멸.
 *
 * 스코프 = 등록정보 + 발행 버전 계보만(임포트·미리보기·편집기 이연) — 배너로
 * 명시. 데이터소스는 기존 `/layouts`(구 명명).
 */

test('배경 CRUD — 배너 + 필수 검증 + 생성/편집/삭제 + 값 결속', async ({ page, request }) => {
  const name = `e2e-bg-${Date.now()}`;
  const renamed = `${name}-renamed`;
  await page.goto('/master/backgrounds');
  await expect(page.getByRole('heading', { name: '배경' })).toBeVisible();

  // ── 이연 안내 배너 ────────────────────────────────────────────────────────
  await expect(page.getByText('CAD/도면/BIM 임포트', { exact: false })).toBeVisible();

  const dialog = page.getByRole('dialog');

  // ── 명칭 필수 검증 ────────────────────────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('배경 추가')).toBeVisible();
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog.getByText('필수 항목입니다')).toBeVisible();

  // ── 생성 (명칭·소스 종류) ─────────────────────────────────────────────────
  await dialog.getByLabel('명칭').fill(name);
  await dialog.getByLabel('소스 종류').fill('DXF');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();

  // ── 편집 (명칭 변경) ──────────────────────────────────────────────────────
  await rowByName(page, name).getByRole('button', { name: '편집' }).click();
  await expect(dialog.getByText('배경 편집')).toBeVisible();
  await dialog.getByLabel('명칭').fill(renamed);
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();
  await page.getByPlaceholder('이름으로 검색…').fill(renamed);
  await expect(rowByName(page, renamed)).toBeVisible();

  // ── API 확인: 값이 그대로 결속됐다 ────────────────────────────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const res = await request.get(
    `/api/v1/layouts?filter[name]=${encodeURIComponent(renamed)}`,
    auth,
  );
  const body = (await res.json()) as {
    items: Array<{ id: string; name: string; cad_source_type: string }>;
  };
  expect(body.items.length).toBe(1);
  expect(body.items[0]).toMatchObject({ name: renamed, cad_source_type: 'DXF' });

  // ── 선택 시 버전 계보 패널 노출 (발행 버전은 없음) ────────────────────────
  await rowByName(page, renamed).getByRole('gridcell', { name: renamed, exact: true }).click();
  await expect(page.getByRole('heading', { name: '발행 버전 계보' })).toBeVisible();

  // ── 정리: 삭제 ────────────────────────────────────────────────────────────
  await rowByName(page, renamed).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, renamed)).toHaveCount(0);
});

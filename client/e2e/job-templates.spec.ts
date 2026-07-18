import { expect, test } from '@playwright/test';
import { apiToken, rowByName } from './helpers';

/**
 * 작업양식(JobTemplate) Pattern A + 미션 골격 실서버 E2E (ADR-021, TASK-137 후속 잔여).
 * 전제/헬퍼 = ./helpers.ts.
 *
 * 커버 흐름: 명칭 필수 검증 → Primitive 스텝 추가 후 action 비움 → 클라 골격
 * 검증 게이트(에러 배너, 다이얼로그 유지) → action 채움 → 생성 → 행 등장 →
 * API 로 mission_skeleton 결속 확인 → 삭제 → 행 소멸.
 *
 * 성공 판정은 다이얼로그 닫힘 + 행 등장/소멸로 한다(토스트 겹침 회피).
 */

test('작업양식 CRUD — 골격 검증 게이트 + Primitive 스텝 생성 + 결속', async ({ page, request }) => {
  const name = `e2e-jt-${Date.now()}`;
  await page.goto('/master/job-templates');
  await expect(page.getByRole('heading', { name: '작업양식' })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // ── 명칭 필수 검증 ────────────────────────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('작업양식 추가')).toBeVisible();
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog.getByText('필수 항목입니다')).toBeVisible();

  // ── 스텝 추가 (Primitive, action 비움) → 골격 검증 게이트 ──────────────────
  await dialog.getByLabel('명칭').fill(name);
  await dialog.getByRole('button', { name: '스텝 추가' }).click();
  await dialog.getByRole('button', { name: '저장' }).click();
  // action 이 비어 유효하지 않다 — 에러 배너가 뜨고 다이얼로그는 유지된다.
  await expect(dialog.getByText('고정작업은 동작이', { exact: false })).toBeVisible();
  await expect(dialog).toBeVisible();

  // ── action 채움 → 생성 ────────────────────────────────────────────────────
  await dialog.getByLabel('동작(action)').fill('navigate');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog).toBeHidden();

  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();

  // ── API 확인: mission_skeleton 이 결속됐다 ────────────────────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const res = await request.get(
    `/api/v1/job-templates?filter[name]=${encodeURIComponent(name)}`,
    auth,
  );
  const body = (await res.json()) as {
    items: Array<{
      id: string;
      name: string;
      mission_skeleton: Array<{ kind: string; action?: string }>;
    }>;
  };
  expect(body.items.length).toBe(1);
  expect(body.items[0].mission_skeleton).toEqual([{ kind: 'Primitive', action: 'navigate' }]);

  // ── 정리: 삭제 ────────────────────────────────────────────────────────────
  await rowByName(page, name).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, name)).toHaveCount(0);
});

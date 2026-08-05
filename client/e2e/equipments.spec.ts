import { expect, test } from './fixtures';
import { apiToken, rowByName } from './helpers';

/**
 * 설비 동적 폼 실서버 E2E (TASK-058C, 시안 J3 `DynamicPropertiesForm`).
 * 전제/헬퍼 = ./helpers.ts.
 *
 * 커버 흐름: 서버 제공 스키마(`GET /equipment-types`)로 렌더된 충전기 제원
 * 필드 → 스키마 유래 검증(필수/숫자) → 저장 시 타입 변환(숫자/스위치) API
 * 확인 → 편집 시드 → no-schema 타입 폴백(JSON 에디터) ↔ 원본 타입 복원 → 삭제.
 */

test('설비 동적 폼 — 스키마 필드·검증·타입 변환·폴백', async ({ page, request, cleanup }) => {
  const name = 'e2e-charger';
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  cleanup.track('equipments', name);
  await cleanup.reclaim();
  await page.goto('/master/equipments');
  await expect(page.getByRole('heading', { name: '설비', exact: true })).toBeVisible();

  // ── 생성: 충전기(기본 타입)의 스키마 필드가 렌더된다 ────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('설비 추가')).toBeVisible();
  await expect(dialog.getByText('타입 제원')).toBeVisible();
  await expect(dialog.getByLabel('정격 출력')).toBeVisible();
  await expect(dialog.getByLabel('지원 로봇 전압')).toBeVisible();
  await expect(dialog.getByRole('combobox', { name: '커넥터 타입' })).toBeVisible();

  // 스키마 유래 검증: 숫자 형식 오류 + 필수 누락이 인라인 에러로 표시된다.
  await dialog.getByLabel('이름').fill(name);
  await dialog.getByLabel('정격 출력').fill('칠');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog.getByText('숫자만 입력할 수 있습니다')).toBeVisible();
  await expect(dialog.getByText('필수 항목입니다')).toBeVisible();

  // 올바른 값으로 저장 — 스위치(자동 도킹)도 켠다.
  await dialog.getByLabel('정격 출력').fill('7.5');
  await dialog.getByLabel('지원 로봇 전압').fill('24');
  await dialog.getByLabel('자동 도킹').check();
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(page.getByText('생성되었습니다.')).toBeVisible();

  // ── API 확인: 폼 값이 타입에 맞게 변환되어 저장됐다 ─────────────────────
  const token = await apiToken(request);
  const listRes = await request.get(
    `/api/v1/equipments?filter[name]=${encodeURIComponent(name)}`,
    { headers: { Authorization: `Bearer ${token}` } },
  );
  const listed = (await listRes.json()) as {
    items: Array<{ id: string; properties: Record<string, unknown> }>;
  };
  expect(listed.items.length).toBe(1);
  expect(listed.items[0].properties).toMatchObject({
    rated_power_kw: 7.5,
    supported_voltage_v: 24,
    connector_type: 'CCS',
    auto_docking: true,
  });

  // ── 편집: 저장된 제원이 폼에 시드되고, 타입 전환은 폴백↔복원이 된다 ──────
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();
  await rowByName(page, name).getByRole('button', { name: '편집' }).click();
  await expect(dialog.getByText('설비 편집')).toBeVisible();
  await expect(dialog.getByLabel('정격 출력')).toHaveValue('7.5');
  await expect(dialog.getByLabel('자동 도킹')).toBeChecked();

  // 스키마 없는 타입(도어) → JSON 폴백 배너 + 에디터.
  await dialog.getByRole('combobox', { name: '설비 타입' }).click();
  await page.getByRole('option', { name: '도어' }).click();
  await expect(dialog.getByText(/제원 스키마가 없어/)).toBeVisible();
  await expect(dialog.getByLabel('제원 JSON')).toBeVisible();

  // 원래 타입(충전기)으로 되돌리면 원본 제원이 복원된다.
  await dialog.getByRole('combobox', { name: '설비 타입' }).click();
  await page.getByRole('option', { name: '충전기' }).click();
  await expect(dialog.getByLabel('정격 출력')).toHaveValue('7.5');
  await dialog.getByRole('button', { name: '취소' }).click();

  // ── 정리: 삭제 ──────────────────────────────────────────────────────────
  await rowByName(page, name).getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('삭제 확인')).toBeVisible();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('삭제되었습니다.')).toBeVisible();
  await expect(rowByName(page, name)).toHaveCount(0);
});

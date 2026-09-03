import { expect, test } from './fixtures';
import { apiToken, rowByName } from './helpers';

/**
 * 설비 2-tier 실서버 E2E (ADR-062, TASK-173 S1 — 시안 `EquipMasterDetail`).
 * 전제/헬퍼 = ./helpers.ts.
 *
 * 커버 흐름: 범용(시스템) 타입 7종이 보인다 → 벤더 타입 추가(종류 스키마
 * `GET /equipment-kinds` 로 렌더된 충전기 제원 → 스키마 유래 검증 → 타입 변환
 * API 확인) → 그 타입 아래 개체 추가(우측 하위 목록·`type_id` 결속 API 확인)
 * → 개체가 있는 타입은 삭제 거절(409) → 개체 삭제 → 타입 삭제.
 */

test('설비 타입·개체 2-tier — 범용 시드·타입 제원·개체 결속·삭제 보호', async ({
  page,
  request,
  cleanup,
}) => {
  const typeName = 'e2e-charger-type';
  const unitName = 'e2e-charger-unit';
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  cleanup.track('equipments', unitName);
  cleanup.track('equipment-types', typeName);
  await cleanup.reclaim();
  await page.goto('/master/equipments');
  await expect(page.getByRole('heading', { name: '설비', exact: true })).toBeVisible();

  // ── 범용 시드: 종류마다 하나씩, 「범용」 배지를 단다 ────────────────────
  await expect(rowByName(page, 'Charger')).toBeVisible();
  await expect(rowByName(page, 'Charger').getByText('범용')).toBeVisible();

  // ── 타입 생성: 충전기(기본 종류)의 스키마 필드가 렌더된다 ────────────────
  await page.getByRole('button', { name: '추가' }).first().click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('설비 타입 추가')).toBeVisible();
  await expect(dialog.getByText('타입 제원')).toBeVisible();
  await expect(dialog.getByLabel('정격 출력')).toBeVisible();
  await expect(dialog.getByRole('combobox', { name: '커넥터 타입' })).toBeVisible();

  // 스키마 유래 검증: 숫자 형식 오류 + 필수 누락이 인라인 에러로 표시된다.
  await dialog.getByLabel('타입 이름').fill(typeName);
  await dialog.getByLabel('정격 출력').fill('칠');
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(dialog.getByText('숫자만 입력할 수 있습니다')).toBeVisible();
  await expect(dialog.getByText('필수 항목입니다')).toBeVisible();

  await dialog.getByLabel('정격 출력').fill('7.5');
  await dialog.getByLabel('지원 로봇 전압').fill('24');
  await dialog.getByLabel('자동 도킹').check();
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(page.getByText('생성되었습니다.').last()).toBeVisible();

  // ── API 확인: 제원이 타입(`spec`)에 타입 변환되어 저장됐다 ────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const typeList = (await (
    await request.get(
      `/api/v1/equipment-types?filter[name]=${encodeURIComponent(typeName)}`,
      auth,
    )
  ).json()) as {
    items: Array<{ id: string; kind: string; is_system: boolean; spec: Record<string, unknown> }>;
  };
  expect(typeList.items.length).toBe(1);
  const typeId = typeList.items[0].id;
  expect(typeList.items[0].kind).toBe('Charger');
  expect(typeList.items[0].is_system).toBe(false);
  expect(typeList.items[0].spec).toMatchObject({
    rated_power_kw: 7.5,
    supported_voltage_v: 24,
    connector_type: 'CCS',
    auto_docking: true,
  });

  // ── 개체 추가: 타입을 고르면 우측에 개체 하위 목록이 열린다 ──────────────
  await page.getByPlaceholder('타입 이름으로 검색…').fill(typeName);
  await expect(rowByName(page, typeName)).toBeVisible();
  await rowByName(page, typeName).click();
  const detail = page.getByRole('heading', { name: typeName });
  await expect(detail).toBeVisible();
  await expect(page.getByText('정격 출력')).toBeVisible();
  await expect(page.getByText('7.5')).toBeVisible();

  const panel = page.getByText('개체', { exact: true }).locator('..').locator('..');
  await panel.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText(`${typeName} 개체 추가`)).toBeVisible();
  await dialog.getByLabel('이름').fill(unitName);
  await dialog.getByRole('button', { name: '저장' }).click();
  await expect(page.getByText('생성되었습니다.').last()).toBeVisible();
  await expect(rowByName(page, unitName)).toBeVisible();
  // 등록 직후는 「미배치」 — 위치는 레이아웃 편집기가 정한다(시안 §3·§5).
  await expect(rowByName(page, unitName).getByText('미배치')).toBeVisible();
  // 「미배치」 필터를 켜도 그대로 보인다(서버 `placed=false` 그림자 필터).
  await page.getByRole('button', { name: '미배치', exact: true }).click();
  await expect(rowByName(page, unitName)).toBeVisible();
  await page.getByRole('button', { name: '전체', exact: true }).click();

  // 편집 다이얼로그에 「타입 교체」가 선다 — 같은 종류의 실제 모델만 후보(시안 §4).
  await rowByName(page, unitName).getByRole('button', { name: '편집' }).click();
  await expect(dialog.getByText('설비 개체 편집')).toBeVisible();
  await expect(dialog.getByRole('combobox', { name: '타입 교체' })).toBeVisible();
  // 후보가 있으면 "배치는 안 바뀐다" 안내, 같은 종류의 다른 실제 모델이 없으면 그 사실을 말한다.
  await expect(
    dialog.getByText(/배치 · 포트 · 직접통신은 바뀌지 않습니다|실제 모델이 아직 없습니다/),
  ).toBeVisible();
  await dialog.getByRole('button', { name: '취소' }).click();

  // API: 개체는 타입을 가리키고, 종류·타입 이름을 타입에서 읽는다.
  const unitList = (await (
    await request.get(`/api/v1/equipments?filter[name]=${encodeURIComponent(unitName)}`, auth)
  ).json()) as {
    items: Array<{ id: string; type_id: string; type_name: string; equipment_type: string }>;
  };
  expect(unitList.items.length).toBe(1);
  expect(unitList.items[0].type_id).toBe(typeId);
  expect(unitList.items[0].type_name).toBe(typeName);
  expect(unitList.items[0].equipment_type).toBe('Charger');

  // ── 삭제 보호: 개체가 있는 타입은 409 ─────────────────────────────────
  const blocked = await request.delete(`/api/v1/equipment-types/${typeId}`, auth);
  expect(blocked.status()).toBe(409);

  // ── 정리: 개체 → 타입 순서로 삭제 ──────────────────────────────────────
  await rowByName(page, unitName).getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('삭제 확인')).toBeVisible();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('삭제되었습니다.').last()).toBeVisible();
  await expect(rowByName(page, unitName)).toHaveCount(0);

  await rowByName(page, typeName).getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('삭제 확인')).toBeVisible();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('삭제되었습니다.').last()).toBeVisible();
  await expect(rowByName(page, typeName)).toHaveCount(0);
});

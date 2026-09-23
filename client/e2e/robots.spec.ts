import { expect, test } from './fixtures';
import { apiToken, rowByName } from './helpers';
import { SEED } from './seed-data';

/**
 * 로봇 Pattern B(레퍼런스+인스턴스) 실서버 E2E (TASK-058D · TASK-176 로봇 슬라이스).
 * 전제/헬퍼 = ./helpers.ts.
 *
 * 커버 흐름: 모델 추가(필수 셋 — 모델명 · 제조사 · 종류, #212 리뷰 R10) → 카드가 편집으로 열려
 * 나머지(구동 · 치수 · 능력 Chip · **적재 자리 셀 배열**: 행/열 가감 · 셀 별칭 · 사용 여부)를 채우고
 * 저장 → factsheet(종류 칩 · 자리 격자) + 개체 하위 목록 → **일괄 추가**(접두어 기본값이 설정에서 미리 채워진다 · 수량 2) → 목록에
 * 시리얼 + 소프트웨어 줄 + 「미배치」 + "운영" 딥링크 → API 로 결속·셀 배열 확인 → 정리.
 *
 * 성공 판정은 토스트 대신 다이얼로그 닫힘 + 행 등장으로 한다 — 연속 생성 시
 * 성공 토스트가 겹쳐 쌓이면 텍스트 매칭이 모호해지기 때문(strict 위반 회피).
 */

test('로봇 모델→인스턴스 마스터-디테일 + 셀 배열 + 일괄 추가', async ({ page, request, cleanup }) => {
  const model = 'e2e-amr';
  const prefix = 'e2e-SN-';
  const serials = [`${prefix}1`, `${prefix}2`];
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  for (const serial of serials) cleanup.track('robot-instances', serial);
  cleanup.track('robot-models', model);
  await cleanup.reclaim();
  await page.goto('/master/robots');
  await expect(page.getByRole('heading', { name: '로봇', exact: true })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // ── 모델(레퍼런스) 추가 = 필수 셋만(R10) ────────────────────────────────────
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('로봇 모델 추가')).toBeVisible();
  await dialog.getByLabel('모델명').fill(model);
  // 종류는 콤보 하나에 일곱(3차 A 4.2) — 기본 「AMR」.
  await expect(dialog.getByRole('combobox', { name: /로봇 종류/ })).toHaveText('AMR');
  // 제조사는 자유 문자열이 아니라 **조직 선택**이다 (ADR-030 Amendment 1).
  await dialog.getByLabel('제조사').click();
  await page.getByRole('option', { name: SEED.organization }).click();
  // 나머지 칸은 추가 폼에 없다 — 만든 뒤 카드 「편집」에서.
  await expect(dialog.getByLabel('폭 W (mm)')).toHaveCount(0);
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  // ── 만든 모델의 카드가 편집으로 열린다 — 나머지를 채우고 저장 ──────────────
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  await expect(page.getByRole('textbox', { name: '모델명', exact: true })).toHaveValue(model);
  // 구동방식은 종류가 정한다(D2): 협동로봇을 고르면 칸이 잠기고, AMR 로 돌아오면 이동 계열 넷이 선다.
  await page.getByRole('combobox', { name: /로봇 종류/ }).click();
  await page.getByRole('option', { name: '협동로봇' }).click();
  // 잠긴 사유는 칸 아래 줄이 아니라 툴팁이다(규칙 18).
  await expect(page.getByText('고정형은 구동 방식이 없습니다')).toHaveCount(0);
  await page.getByTestId('robot-drive').locator('xpath=ancestor::span[1]').hover();
  await expect(page.getByRole('tooltip')).toHaveText('고정형은 구동 방식이 없습니다');
  await page.getByRole('combobox', { name: /로봇 종류/ }).click();
  await page.getByRole('option', { name: 'AMR', exact: true }).click();
  await page.getByRole('combobox', { name: '구동 방식' }).click();
  await page.getByRole('option', { name: '메카넘' }).click();
  await page.getByLabel('폭 W (mm)').fill('900');
  await page.getByLabel('최대 적재 (kg)').fill('150');
  // 배터리 · 통신 = 카탈로그 콤보 + 「직접 입력…」(D3) — 하나는 목록에서, 하나는 손으로.
  await page.getByRole('combobox', { name: '배터리' }).click();
  await page.getByRole('option', { name: 'LiFePO₄ 48V' }).click();
  await page.getByRole('combobox', { name: '통신' }).click();
  await page.getByRole('option', { name: '직접 입력…' }).click();
  await page.getByLabel('통신 직접 입력').fill('Wi-Fi 6E');
  // 접두어 = 모델 > 전역 설정(D6 · S10) — 모델에 적으면 일괄 추가가 그것으로 채워진다.
  await page.getByLabel('시리얼 접두어').fill('e2e-M-');
  // 적재 자리 = 「다중 적재」가 켜질 때만 셀 배열(3차 A 4.1) — 켜는 순간 1×2 로 시작한다.
  // 셀은 지우지 않고 끈다.
  await expect(page.getByText('자리 1 — 한 번에 하나만 싣습니다')).toBeVisible();
  await page.getByRole('switch', { name: '다중 적재' }).click();
  await expect(page.getByTestId('cell-array-cols')).toHaveValue('2');
  await page.getByRole('button', { name: 'A2', exact: true }).click();
  await page.getByLabel('별칭').fill('오른쪽');
  await page.getByRole('switch', { name: '사용' }).click();
  await expect(page.getByText('비활성 1', { exact: true })).toBeVisible();
  // 어휘는 카탈로그가 정한다(ADR-038 — 카탈로그 밖 문자열은 422). 하나는
  // 카탈로그에서, 하나는 `x-` 벤더 확장에서 골라 두 경로를 함께 덮는다.
  const caps = page.getByRole('combobox', { name: '능력', exact: true });
  await caps.fill('navigation');
  await caps.press('Enter');
  await caps.fill('x-probe-tow');
  await caps.press('Enter');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();

  // ── 상세(factsheet + 자리 격자 + 개체 섹션) ────────────────────────────────
  await page.getByPlaceholder('모델명으로 검색…').fill(model);
  await expect(rowByName(page, model)).toBeVisible();
  await expect(page.getByRole('heading', { name: model })).toBeVisible();
  await expect(page.getByRole('heading', { name: '개체', exact: true })).toBeVisible();
  await expect(page.getByText('비활성 1', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'A2 사용 안 함' })).toBeVisible();

  // ── 인스턴스 일괄 추가: 접두어는 모델값으로 미리 채워진다(모델 > 전역 설정, D6) ──
  // 전역 설정값은 settings.spec 이 다른 워커에서 잠시 바꾸므로(#196 실측 경합) 모델
  // 접두어를 기대한다 — 그것이 곧 D6 의 검증이다.
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  await expect(page.getByText('e2e-M-', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: '추가' }).last().click();
  await expect(dialog.getByText('개체 추가 · ')).toBeVisible();
  const prefixField = dialog.getByLabel('시리얼 접두어');
  await expect(prefixField).toHaveValue('e2e-M-');
  await prefixField.fill(prefix);
  await dialog.getByLabel('수량').fill('2');
  await expect(dialog.getByTestId('batch-preview')).toContainText(serials[1]);
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(dialog).toBeHidden();

  // 인스턴스 행: 시리얼 + 소프트웨어 줄 + 「미배치」 + "운영" 딥링크 + 소프트웨어 아이콘.
  for (const serial of serials) {
    await expect(rowByName(page, serial)).toBeVisible();
  }
  const first = rowByName(page, serials[0]);
  await expect(first.getByText('소프트웨어 미설치')).toBeVisible();
  await expect(first.getByText('미배치')).toBeVisible();
  await expect(first.getByRole('link', { name: '운영' })).toBeVisible();
  await expect(first.getByRole('link', { name: '소프트웨어에서 관리' })).toBeVisible();

  // 편집 = 카드 안(규칙 13 · TASK-189 A7) — 행에는 편집 아이콘이 없고, 머리 「편집」이 카드 본문을 폼으로 바꾼다.
  await expect(rowByName(page, model).getByRole('button', { name: '편집' })).toHaveCount(0);
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  // 편집 폼이 저장된 셀 배열을 그대로 다시 연다.
  await expect(page.getByText('비활성 1', { exact: true })).toBeVisible();
  await page.getByTestId('edit-toggle-bar').getByRole('button', { name: '취소' }).click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await expect(page.getByRole('heading', { name: '개체', exact: true })).toBeVisible();
  await expect(rowByName(page, serials[0])).toBeVisible();

  // ── API 확인: 종류 · 셀 배열 · 결속 ───────────────────────────────────────
  const modelsRes = await request.get(
    `/api/v1/robot-models?filter[name]=${encodeURIComponent(model)}`,
    auth,
  );
  const models = (await modelsRes.json()) as {
    items: Array<{
      id: string;
      capabilities: unknown;
      robot_kind: string;
      drive: string | null;
      multi_load: boolean;
      battery: string | null;
      comm: string | null;
      width_mm: number | null;
      payload_slots: { rows: number; cols: number; levels: number; cells: Array<{ id: string; label?: string; enabled: boolean }> };
    }>;
  };
  expect(models.items.length).toBe(1);
  const created = models.items[0];
  expect(created.capabilities).toEqual(['navigation', 'x-probe-tow']);
  expect(created.robot_kind).toBe('amr');
  expect(created.drive).toBe('mecanum');
  expect(created.multi_load).toBe(true);
  expect(created.battery).toBe('LiFePO₄ 48V');
  expect(created.comm).toBe('Wi-Fi 6E');
  expect((created as { serial_prefix: string | null }).serial_prefix).toBe('e2e-M-');
  expect(created.width_mm).toBe(900);
  expect(created.payload_slots).toMatchObject({ rows: 1, cols: 2, levels: 1 });
  expect(created.payload_slots.cells.map((c) => [c.id, c.enabled, c.label ?? null])).toEqual([
    ['A1', true, null],
    ['A2', false, '오른쪽'],
  ]);

  const instRes = await request.get(`/api/v1/robot-instances?filter[model_id]=${created.id}`, auth);
  const instances = (await instRes.json()) as {
    items: Array<{ serial_number: string; model_id: string; placements: unknown[]; software: unknown[] }>;
  };
  expect(instances.items.map((i) => i.serial_number).sort()).toEqual(serials);
  expect(instances.items[0]).toMatchObject({ model_id: created.id, placements: [], software: [] });

  // ── 「모델 교체」(ADR-069 · TASK-180 S8): 같은 종류의 다른 모델로 개체를 옮긴다 ──
  // 후보는 같은 종류(AMR)만 — 지게차형 모델은 목록에 서지 않는다.
  const otherModel = 'e2e-amr-b';
  const forklift = 'e2e-forklift';
  cleanup.track('robot-models', otherModel);
  cleanup.track('robot-models', forklift);
  for (const [name, kind] of [
    [otherModel, 'amr'],
    [forklift, 'forklift'],
  ] as const) {
    const res = await request.post('/api/v1/robot-models', { ...auth, data: { name, robot_kind: kind } });
    expect(res.status()).toBe(201);
  }
  await rowByName(page, serials[0]).getByRole('button', { name: '모델 교체' }).click();
  await expect(dialog.getByText('모델 교체', { exact: true })).toBeVisible();
  await expect(dialog.getByText(`${serials[0]} 가 가리키는 모델을 바꿉니다`)).toBeVisible();
  await expect(dialog.getByRole('radio', { name: forklift })).toHaveCount(0);
  // 고르기 전에는 주 버튼이 「모델을 고르세요」로 잠겨 있다.
  await expect(dialog.getByRole('button', { name: '모델을 고르세요' })).toBeDisabled();
  await dialog.getByRole('radio', { name: otherModel }).click();
  await dialog.getByRole('button', { name: '모델 교체' }).click();
  await expect(dialog).toBeHidden();
  // 이 패널은 현재 모델의 개체만 보이므로 옮겨 간 개체는 목록을 떠난다.
  await expect(rowByName(page, serials[0])).toHaveCount(0);
  await expect(rowByName(page, serials[1])).toBeVisible();

  const swappedRes = await request.get(
    `/api/v1/robot-instances?filter[serial_number]=${encodeURIComponent(serials[0])}`,
    auth,
  );
  const swapped = (await swappedRes.json()) as {
    items: Array<{ model_id: string; type_swapped_from: { id: string; name: string } | null }>;
  };
  expect(swapped.items.length).toBe(1);
  expect(swapped.items[0].model_id).not.toBe(created.id);
  expect(swapped.items[0].type_swapped_from).toMatchObject({ id: created.id, name: model });

  // ── 정리: 남은 인스턴스(모델 선택 유지) → 모델 삭제. 옮겨 간 개체와 모델 둘은
  // cleanup 픽스처가 이름으로 치운다.
  await rowByName(page, serials[1]).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, serials[1])).toHaveCount(0);

  await rowByName(page, model).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, model)).toHaveCount(0);
});

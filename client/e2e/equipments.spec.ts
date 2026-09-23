import { expect, test } from './fixtures';
import { apiToken, rowByName } from './helpers';
import { SEED } from './seed-data';

/**
 * 설비 2-tier 실서버 E2E (ADR-062 · TASK-173 S1 · TASK-176 설비 슬라이스 — 시안
 * `EquipMasterDetail` #191). 전제/헬퍼 = ./helpers.ts.
 *
 * 커버 흐름: 범용(시스템) 타입이 보인다 → 벤더 타입 추가(필수 셋 — 이름 · 종류 · 제조사 = 조직 선택
 * **필수**, #212 리뷰 R10) → 카드가 편집으로 열려 치수 W/D/H · **포트 배열** 셀 배열(행/열 가감 · 포트
 * 사용 안 함) · 종류 스키마 제원(스키마 유래 검증)을 채우고 저장 → 상세에 포트 배열 요약 + 격자 · 치수 → 그 타입 아래 개체 **일괄 추가**
 * (자산번호 접두어가 설정 기본값으로 미리 채워진다 · 수량 2) → 「미배치」 · 타입 교체 →
 * API 로 치수 · 포트 · 결속 확인 → 개체가 있는 타입은 삭제 거절(409) → 개체 삭제 → 타입 삭제.
 */

test('설비 타입·개체 2-tier — 범용 시드·포트 배열·치수·일괄 추가·삭제 보호', async ({
  page,
  request,
  cleanup,
}) => {
  const typeName = 'e2e-charger-type';
  const prefix = 'e2e-EQ-';
  const unitNames = [`${prefix}1`, `${prefix}2`];
  // 고정 이름이므로 이전 실행이 죽으며 남긴 행을 먼저 치운다 (#115, 이월 A9).
  for (const name of unitNames) cleanup.track('equipments', name);
  cleanup.track('equipment-types', typeName);
  await cleanup.reclaim();
  await page.goto('/master/equipments');
  await expect(page.getByRole('heading', { name: '설비', exact: true })).toBeVisible();

  // ── 범용 시드: 종류마다 하나씩, 「범용」 배지를 단다 ────────────────────
  await expect(rowByName(page, 'Charger')).toBeVisible();
  await expect(rowByName(page, 'Charger').getByText('범용')).toBeVisible();
  // 범용 타입의 카드는 「편집」이 잠기고 사유가 선다(규칙 18 · S9). 행에 편집 아이콘은 없다.
  await expect(rowByName(page, 'Charger').getByRole('button', { name: '편집' })).toHaveCount(0);
  await rowByName(page, 'Charger').click();
  await expect(page.getByTestId('detail-edit-locked')).toHaveAttribute('aria-label', '범용(시스템 제공) 타입은 고칠 수 없습니다');
  await rowByName(page, 'Charger').click();

  // ── 타입 추가 = 필수 셋(R10) — 이름 · 종류 · 제조사. 제원 · 치수 · 포트는 카드에서 ─────
  await page.getByRole('button', { name: '추가' }).first().click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('설비 타입 추가')).toBeVisible();
  await expect(dialog.getByText('타입 제원')).toHaveCount(0);
  await expect(dialog.getByRole('combobox', { name: /종류/ })).toHaveText('충전기');

  // 검증: 벤더 타입은 제조사 필수.
  await dialog.getByLabel('타입 이름').fill(typeName);
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog.getByText('벤더 타입은 제조사를 골라야 합니다')).toBeVisible();
  // 제조사는 자유 문자열이 아니라 **조직 선택**이다 (ADR-030 Amendment 1).
  await dialog.getByLabel('제조사').click();
  await page.getByRole('option', { name: SEED.organization }).click();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  // ── 만든 타입의 카드가 편집으로 열린다 — 충전기(기본 종류)의 스키마 필드가 선다 ──────
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  const specEditor = page.getByTestId('type-spec-editor');
  await expect(specEditor.getByLabel('정격 출력')).toBeVisible();
  await expect(specEditor.getByRole('combobox', { name: '커넥터 타입' })).toBeVisible();
  // 검증: 숫자 형식 오류 + 필수 누락이 인라인 에러로 표시된다.
  await specEditor.getByLabel('정격 출력').fill('칠');
  await page.getByTestId('edit-toggle-save').click();
  await expect(specEditor.getByText('숫자만 입력할 수 있습니다')).toBeVisible();
  await expect(specEditor.getByText('필수 항목입니다')).toBeVisible();
  // 치수 — 축마다 한 칸 + 단위 셀(R4).
  await page.getByLabel('폭 W (mm)').fill('250');
  await page.getByLabel('높이 H (mm)').fill('400');
  // 포트 배열 = 셀 배열: 행 추가 → 1×1×1, 열 추가 → 1×2. 포트는 지우지 않고 끈다.
  await page.getByRole('button', { name: '행 추가' }).click();
  await page.getByRole('button', { name: '열 추가' }).click();
  await expect(page.getByTestId('cell-array-cols')).toHaveValue('2');
  await page.getByRole('button', { name: 'A2', exact: true }).click();
  await page.getByLabel('별칭').fill('우측 입고구');
  await page.getByRole('switch', { name: '사용' }).click();
  // 칸마다 방향 · 오프셋도 선언한다 — 개체 등록이 이 값을 복사한다(ADR-066 A4 결정 24).
  await page.getByRole('combobox', { name: '방향' }).click();
  await page.getByRole('option', { name: '출고' }).click();
  await page.getByLabel('오프셋 X').fill('0');
  await page.getByLabel('오프셋 Y').fill('-300');
  await page.getByLabel('오프셋 Z').fill('900');
  await expect(page.getByText('비활성 1', { exact: true })).toBeVisible();
  await specEditor.getByLabel('정격 출력').fill('7.5');
  await specEditor.getByLabel('지원 로봇 전압').fill('24');
  await specEditor.getByLabel('자동 도킹').check();
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();

  // ── API 확인: 제원 · 치수 · 포트 배열이 타입에 저장됐다 ────────────────
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const typeList = (await (
    await request.get(
      `/api/v1/equipment-types?filter[name]=${encodeURIComponent(typeName)}`,
      auth,
    )
  ).json()) as {
    items: Array<{
      id: string;
      kind: string;
      is_system: boolean;
      manufacturer_id: string | null;
      width_mm: number | null;
      depth_mm: number | null;
      height_mm: number | null;
      spec: Record<string, unknown>;
      ports: {
        rows: number;
        cols: number;
        levels: number;
        cells: Array<{
          id: string;
          label?: string;
          enabled: boolean;
          direction?: string;
          offset?: { x: number; y: number; z: number };
        }>;
      };
    }>;
  };
  expect(typeList.items.length).toBe(1);
  const created = typeList.items[0];
  const typeId = created.id;
  expect(created.kind).toBe('Charger');
  expect(created.is_system).toBe(false);
  expect(created.manufacturer_id).not.toBeNull();
  expect([created.width_mm, created.depth_mm, created.height_mm]).toEqual([250, null, 400]);
  expect(created.spec).toMatchObject({
    rated_power_kw: 7.5,
    supported_voltage_v: 24,
    connector_type: 'CCS',
    auto_docking: true,
  });
  expect(created.ports).toMatchObject({ rows: 1, cols: 2, levels: 1 });
  expect(created.ports.cells.map((c) => [c.id, c.enabled, c.label ?? null])).toEqual([
    ['A1', true, null],
    ['A2', false, '우측 입고구'],
  ]);
  // 방향 · 오프셋은 선언한 칸에만 실린다 — 빈 값은 키째로 빠진다(캐노니컬 기본으로 읽힌다).
  expect(created.ports.cells[0].direction).toBeUndefined();
  expect(created.ports.cells[1]).toMatchObject({ direction: 'Out', offset: { x: 0, y: -300, z: 900 } });

  // ── 상세(포트 배열 요약 + 격자 · 치수 · 제원) + 개체 하위 목록 — 만든 행은 이미 골라져 있다
  // (행을 다시 누르면 선택이 풀린다).
  await page.getByPlaceholder('타입 이름으로 검색…').fill(typeName);
  await expect(rowByName(page, typeName)).toBeVisible();
  await expect(page.getByRole('heading', { name: typeName })).toBeVisible();
  await expect(page.getByText('2포트 · 1×2 · 비활성 1').first()).toBeVisible();
  await expect(page.getByText('250 × — × 400 mm')).toBeVisible();
  await expect(page.getByRole('button', { name: 'A2 사용 안 함' })).toBeVisible();
  await expect(page.getByText('정격 출력')).toBeVisible();
  await expect(page.getByText('7.5 kW', { exact: true })).toBeVisible();

  // ── 타입 편집 = 카드 인라인(TASK-180 S9) — 치수 · 제원을 고치고 저장한다. 포트 배열도 여기서
  // 고친다(ADR-066 결정 4 — 포트 수와 셀 구조는 타입에서만 바뀐다).
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  await expect(page.getByTestId('cell-array-cols')).toHaveValue('2');
  await page.getByLabel('깊이 D (mm)').fill('300');
  await page.getByTestId('type-spec-editor').getByLabel('정격 출력').fill('11');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByText('저장되었습니다.')).toBeVisible();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await expect(page.getByText('250 × 300 × 400 mm')).toBeVisible();
  // 제원 값은 단위를 붙여 읽는다(F16).
  await expect(page.getByText('11 kW', { exact: true })).toBeVisible();
  const afterEdit = (await (await request.get(`/api/v1/equipment-types/${typeId}`, auth)).json()) as {
    depth_mm: number | null;
    spec: Record<string, unknown>;
    ports: { cells: unknown[] };
  };
  expect(afterEdit.depth_mm).toBe(300);
  expect(afterEdit.spec).toMatchObject({ rated_power_kw: 11, connector_type: 'CCS', auto_docking: true });
  expect(afterEdit.ports.cells.length).toBe(2);

  // ── 개체 일괄 추가: 자산번호 접두어는 설정 기본값으로 미리 채워진다 ─────────
  await page.getByRole('button', { name: '추가' }).last().click();
  await expect(dialog.getByText('개체 추가 · ')).toBeVisible();
  const prefixField = dialog.getByLabel('자산번호 접두어');
  await expect(prefixField).toHaveValue('EQP-');
  await expect(dialog.getByRole('link', { name: '설정' })).toBeVisible();
  await prefixField.fill(prefix);
  await dialog.getByLabel('수량').fill('2');
  await expect(dialog.getByTestId('batch-preview')).toContainText(unitNames[1]);
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(dialog).toBeHidden();
  for (const name of unitNames) {
    await expect(rowByName(page, name)).toBeVisible();
  }
  // 등록 직후는 「미배치」 — 위치는 레이아웃 편집기가 정한다(시안 §3·§5).
  await expect(rowByName(page, unitNames[0]).getByText('미배치')).toBeVisible();
  // 「미배치」 필터를 켜도 그대로 보인다(서버 `placed=false` 그림자 필터).
  await page.getByRole('button', { name: '미배치', exact: true }).click();
  await expect(rowByName(page, unitNames[0])).toBeVisible();
  await page.getByRole('button', { name: '전체', exact: true }).click();

  // 개체를 고르면 「설비 속성」 카드가 선다(세 칸 · Master #201 — 좁은 창에서는 오른쪽 드로어 · R6).
  // 「타입 교체」는 머리 버튼 — 같은 종류의 실제 모델만 후보(공통 교체 다이얼로그 · ADR-069).
  await rowByName(page, unitNames[0]).click();
  const card = page.getByTestId('equipment-unit-card');
  await expect(card).toBeVisible();
  await card.getByRole('button', { name: '타입 교체' }).click();
  const swapDialog = page.getByRole('dialog', { name: '타입 교체' });
  await expect(swapDialog).toBeVisible();
  await swapDialog.getByRole('button', { name: '취소' }).click();
  await expect(swapDialog).toBeHidden();
  // 포트는 개체가 소유한다(ADR-066) — 등록 때 타입 배열(1×2 · A2 사용 안 함 · 출고 · 오프셋)이
  // 채웠다. 셀 구조 타입이라 격자 칸으로 선다(디자인 4차 M1 · M6) — 칸은 키만 보이고 방향 · 사용
  // 여부는 툴팁이 든다. 고친 것은 고른 포트 상세다.
  const portRows = card.getByTestId('equipment-port-row');
  await expect(portRows).toHaveCount(2);
  await expect(card.getByText('2포트 · 비활성 1')).toBeVisible();
  await expect(portRows.nth(1)).toHaveAttribute('title', /출고/);
  await expect(portRows.nth(1)).toHaveAttribute('title', /사용 안 함/);
  // 포트의 수는 타입이 정한다(ADR-066 결정 4) — 개체는 더하거나 지우지 않고 값만 고친다.
  await expect(card.getByRole('button', { name: '+ 포트' })).toHaveCount(0);
  await expect(card.getByRole('button', { name: '삭제', exact: true })).toHaveCount(0);
  await card.getByTestId('unit-card-edit').click();
  await portRows.nth(0).click();
  const portDetail = card.getByTestId('equipment-port-selected');
  await portDetail.getByLabel('별칭').fill('좌측 입고');
  // 통신 ID 는 **규약 매체가 RF 일 때만** 선다 — IR 은 마주봄이 주소다(규칙 24).
  await expect(portDetail.getByLabel('통신 ID')).toBeHidden();
  await portDetail.getByRole('combobox', { name: '규약' }).click();
  await page.getByRole('option', { name: /프로브 표준 이재 RF/ }).click();
  await portDetail.getByLabel('통신 ID').fill('STK-A1');
  // 방향 · 오프셋도 개체가 든다(편집기는 읽기만 한다).
  await portDetail.getByRole('combobox', { name: '방향' }).click();
  await page.getByRole('option', { name: '입고' }).click();
  await portDetail.getByLabel('오프셋 X').fill('120');
  await portDetail.getByLabel('오프셋 Z').fill('900');
  await card.getByTestId('edit-toggle-save').click();
  await expect(card.getByTestId('edit-toggle-save')).toBeHidden();
  await expect(card.getByText('2포트 · 비활성 1')).toBeVisible();
  // 카드를 닫는다 — 드로어면 뒤의 목록을 가린다.
  await card.getByRole('button', { name: '닫기' }).click();
  await expect(card).toBeHidden();

  // API: 개체는 타입을 가리키고, 종류·타입 이름을 타입에서 읽는다.
  const unitList = (await (
    await request.get(`/api/v1/equipments?filter[type_id]=${typeId}`, auth)
  ).json()) as {
    items: Array<{ name: string; type_id: string; type_name: string; equipment_type: string; placed: boolean }>;
  };
  expect(unitList.items.map((u) => u.name).sort()).toEqual(unitNames);
  const edited = (
    unitList.items as Array<{
      name: string;
      ports: Array<{
        id: string;
        label?: string;
        comm_id?: string;
        enabled?: boolean;
        direction?: string;
        offset?: { x: number; y: number; z: number };
        direct_comm?: { protocol_id: string };
      }>;
    }>
  ).find((u) => u.name === unitNames[0]);
  expect(edited?.ports.map((p) => p.id)).toEqual(['A1', 'A2']);
  expect(edited?.ports[1].enabled).toBe(false);
  // 타입 칸이 선언한 방향 · 오프셋이 등록 때 개체 포트로 복사됐다.
  expect(edited?.ports[1]).toMatchObject({ direction: 'Out', offset: { x: 0, y: -300, z: 900 } });
  expect(edited?.ports[0]).toMatchObject({
    label: '좌측 입고',
    comm_id: 'STK-A1',
    direction: 'In',
    offset: { x: 120, y: 0, z: 900 },
  });
  expect(edited?.ports[0].direct_comm?.protocol_id).toBeTruthy();
  expect(unitList.items[0]).toMatchObject({ type_id: typeId, type_name: typeName, equipment_type: 'Charger', placed: false });

  // ── 삭제 보호: 개체가 있는 타입은 409 ─────────────────────────────────
  const blocked = await request.delete(`/api/v1/equipment-types/${typeId}`, auth);
  expect(blocked.status()).toBe(409);

  // ── 정리: 개체 → 타입 순서로 삭제 ──────────────────────────────────────
  for (const name of unitNames) {
    await rowByName(page, name).getByRole('button', { name: '삭제' }).click();
    await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
    await expect(rowByName(page, name)).toHaveCount(0);
  }

  await rowByName(page, typeName).getByRole('button', { name: '삭제' }).click();
  await expect(page.getByText('삭제 확인')).toBeVisible();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, typeName)).toHaveCount(0);
});

/**
 * 셀 격자 = **한 행렬**이고 고르기는 여럿이다 (🧭 2026-09-20 · B70 S2).
 *
 * 단마다 판을 따로 두던 것을 한 행렬로 폈다 — 단은 왼쪽 머리칸(높은 단이 위), 열은 위쪽
 * 머리칸이고 둘 다 눌러서 그 줄 · 그 열을 통째로 고른다. 칸은 shift 연속 · ctrl 다중 ·
 * 끌어서 영역으로 고르고, 고른 것이 여럿이면 속성 한 벌이 **전부에** 간다(별칭만 잠긴다 —
 * 칸마다 다른 이름이라 한꺼번에 덮을 값이 아니다).
 */
test('셀 격자 — 단 · 열 머리칸 · shift 연속 · ctrl 다중 · 끌어서 영역 · 배치 편집', async ({ page, cleanup }) => {
  // 포트 배열은 타입 카드 편집에서 고친다(추가 다이얼로그 = 필수 셋 · #212 리뷰 R10) — 타입을 하나 만들고
  // 열린 편집 카드에서 격자를 다룬 뒤 취소한다. 타입은 cleanup 이 치운다.
  const typeName = 'e2e-cell-grid-type';
  cleanup.track('equipment-types', typeName);
  await cleanup.reclaim();
  await page.goto('/master/equipments');
  await page.getByRole('button', { name: '추가' }).first().click();
  const addDialog = page.getByRole('dialog');
  await expect(addDialog.getByText('설비 타입 추가')).toBeVisible();
  await addDialog.getByLabel('타입 이름').fill(typeName);
  await addDialog.getByLabel('제조사').click();
  await page.getByRole('option', { name: SEED.organization }).click();
  await addDialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(addDialog).toBeHidden();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  // 격자 조작은 편집 중인 카드 안 — 페이지에 셀 배열은 이 하나다.
  const dialog = page;

  // 1행 × 3열 × 2단 — 줄 둘(2단 · 1단), 열 셋.
  // 「행 추가」 하나가 0×0×0 을 1×1×1 로 세운다 — 거기서 열 둘 · 단 하나를 더한다.
  await dialog.getByRole('button', { name: '행 추가' }).click();
  for (let i = 0; i < 2; i += 1) await dialog.getByRole('button', { name: '열 추가' }).click();
  await dialog.getByRole('button', { name: '단 추가' }).click();

  const grid = dialog.getByTestId('cell-array-layout');
  const selected = dialog.getByTestId('cell-array-selected');
  const cell = (id: string) => grid.getByRole('button', { name: id, exact: true });
  // 줄 머리는 높은 단이 위다.
  await expect(dialog.getByTestId('cell-row-head').first()).toHaveText('2단');

  // ── 하나 ──────────────────────────────────────────────────────────────
  await cell('A1-L1').click();
  await expect(selected).toContainText('A1-L1');

  // ── ctrl 다중: 떨어진 칸을 더한다 ─────────────────────────────────────
  await cell('A3-L1').click({ modifiers: ['ControlOrMeta'] });
  await expect(selected).toContainText('2개 선택');
  // 별칭은 칸마다 다른 이름이라 한꺼번에 덮어쓸 값이 아니다 — 잠그지 않고 **행째 걷는다**
  // (🧭 2026-09-20 답 2). 잠긴 칸은 사람이 사유를 찾게 만들고, 한 칸으로 돌아오면 행이
  // 다시 서는 것이 그 순간의 설명이다.
  await expect(dialog.getByLabel('별칭')).toHaveCount(0);
  await cell('A3-L1').click({ modifiers: ['ControlOrMeta'] });
  await expect(selected).toContainText('A1-L1');
  await expect(dialog.getByLabel('별칭')).toBeEnabled();
  await cell('A3-L1').click({ modifiers: ['ControlOrMeta'] });
  await expect(selected).toContainText('2개 선택');

  // ── shift 연속: 기준점(A1-L1)에서 A3-L1 까지 ──────────────────────────
  await cell('A1-L1').click();
  await cell('A3-L1').click({ modifiers: ['Shift'] });
  await expect(selected).toContainText('3개 선택');

  // ── 머리칸: 한 단 전체 · 한 열 전체 ───────────────────────────────────
  await dialog.getByTestId('cell-row-head').first().click();
  await expect(selected).toContainText('3개 선택');
  await dialog.getByTestId('cell-col-head').first().click();
  await expect(selected).toContainText('2개 선택');

  // ── 끌어서 영역: A1-L2 에서 A2-L1 까지 = 네 칸 ────────────────────────
  await cell('A1-L2').hover();
  await page.mouse.down();
  await cell('A2-L1').hover();
  await page.mouse.up();
  await expect(selected).toContainText('4개 선택');

  // ── 배치 편집: 고른 넷을 한 번에 끈다 ─────────────────────────────────
  await dialog.getByRole('switch', { name: '사용' }).click();
  for (const id of ['A1-L2', 'A2-L2', 'A1-L1', 'A2-L1']) {
    await expect(cell(`${id} 사용 안 함`)).toBeVisible();
  }
  // 고르지 않은 칸은 그대로다.
  await expect(cell('A3-L1')).toBeVisible();

  await page.getByTestId('edit-toggle-bar').getByRole('button', { name: '취소' }).click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
});

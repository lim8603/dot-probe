import { expect, test } from './fixtures';
import { apiToken, genericRowByName, rowByName } from './helpers';
import { SEED } from './seed-data';

/**
 * Equipment 2-tier live-server e2e (ADR-062). Assumptions and helpers: ./helpers.ts.
 *
 * Flow: the generic (system) types show → add a vendor type (the required three: name,
 * kind, and a manufacturer picked from organizations) → the card opens in edit mode;
 * fill dimensions W/D/H, the port array (add rows and columns, disable a port) and the
 * kind's schema specs (schema-derived validation), then save → the detail shows the port
 * array summary and grid and the dimensions → batch-add instances under that type (the
 * asset-number prefix is prefilled from settings; quantity 2) → "unplaced" and the swap-type
 * dialog → check dimensions, ports and binding through the API → a type with instances
 * refuses deletion (409) → delete the instances → delete the type.
 */

test('equipment type and instance 2-tier: generic seed, port array, dimensions, batch add, delete protection', async ({
  page,
  request,
  cleanup,
}) => {
  const typeName = 'e2e-charger-type';
  const prefix = 'e2e-EQ-';
  const unitNames = [`${prefix}1`, `${prefix}2`];
  // Fixed names, so first remove rows a crashed previous run left behind.
  for (const name of unitNames) cleanup.track('equipments', name);
  cleanup.track('equipment-types', typeName);
  await cleanup.reclaim();
  await page.goto('/master/equipments');
  await expect(page.getByRole('heading', { name: '설비', exact: true })).toBeVisible();

  // Generic seed: one per kind, each with the generic badge.
  await expect(genericRowByName(page, '충전기')).toBeVisible();
  await expect(genericRowByName(page, '충전기').getByText('범용')).toBeVisible();
  // A generic type's card locks editing and shows the reason; its row has no edit icon.
  await expect(genericRowByName(page, '충전기').getByRole('button', { name: '편집' })).toHaveCount(0);
  await genericRowByName(page, '컨베이어').click();
  await expect(page.getByTestId('detail-edit-locked')).toHaveAttribute('aria-label', '범용(시스템 제공) 타입은 고칠 수 없습니다');
  await genericRowByName(page, '컨베이어').click();

  // Adding a type takes the required three (name, kind, manufacturer); specs, dimensions and ports are edited on the card.
  await page.getByRole('button', { name: '추가' }).first().click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('설비 타입 추가')).toBeVisible();
  await expect(dialog.getByText('타입 제원')).toHaveCount(0);
  // Nothing is chosen for the user: kind and manufacturer start on "choose" and Add waits for both.
  await expect(dialog.getByRole('combobox', { name: /종류/ })).toHaveText('고르기…');
  await dialog.getByLabel('타입 이름').fill(typeName);
  const add = dialog.getByRole('button', { name: '추가', exact: true });
  await expect(add).toBeDisabled();
  await expect(dialog.getByText('아직 고르지 않은 칸: 종류 · 제조사')).toBeVisible();
  await dialog.getByRole('combobox', { name: /종류/ }).click();
  await page.getByRole('option', { name: '충전기', exact: true }).click();
  await expect(dialog.getByText('아직 고르지 않은 칸: 제조사')).toBeVisible();
  // The manufacturer is an organization pick, not free text (ADR-030).
  await dialog.getByLabel('제조사').click();
  await page.getByRole('option', { name: SEED.organization }).click();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  // The new type's card opens in edit mode with the schema fields of Charger, the default kind.
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  const specEditor = page.getByTestId('type-spec-editor');
  await expect(specEditor.getByLabel('정격 출력')).toBeVisible();
  await expect(specEditor.getByRole('combobox', { name: '커넥터 타입' })).toBeVisible();
  // Validation: a bad number and a missing required field show inline errors. The rated power is
  // the one required field of a charger (ADR-114).
  await specEditor.getByLabel('정격 출력').fill('칠');
  await page.getByTestId('edit-toggle-save').click();
  await expect(specEditor.getByText('숫자만 입력할 수 있습니다')).toBeVisible();
  await expect(specEditor.getByText('필수 항목입니다')).toHaveCount(0);
  await specEditor.getByLabel('정격 출력').fill('');
  await page.getByTestId('edit-toggle-save').click();
  await expect(specEditor.getByText('필수 항목입니다')).toHaveCount(1);
  // Dimensions: one field per axis plus a unit cell.
  await page.getByLabel('폭 W (mm)').fill('250');
  await page.getByLabel('높이 H (mm)').fill('400');
  // Port array as a cell array: add row → 1×1×1, add column → 1×2. A port is disabled, not deleted.
  await page.getByRole('button', { name: '행 추가' }).click();
  await page.getByRole('button', { name: '열 추가' }).click();
  await expect(page.getByTestId('cell-array-cols')).toHaveValue('2');
  await page.getByRole('button', { name: 'A2', exact: true }).click();
  await page.getByLabel('별칭').fill('우측 입고구');
  await page.getByRole('switch', { name: '사용' }).click();
  // Each cell also declares direction and offset; registering an instance copies them (ADR-066).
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

  // API check: specs, dimensions and the port array are stored on the type.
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
          contact_offset?: { x: number; y: number; z: number };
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
  // Direction and offset are stored only on cells that declare them; empty values drop the key and read as the canonical default.
  expect(created.ports.cells[0].direction).toBeUndefined();
  expect(created.ports.cells[1]).toMatchObject({ direction: 'Out', contact_offset: { x: 0, y: -300, z: 900 } });

  // Detail (port array summary and grid, dimensions, specs) and the instance sub-list. The new
  // row is already selected; clicking it again would clear the selection.
  await page.getByPlaceholder('타입 이름으로 검색…').fill(typeName);
  await expect(rowByName(page, typeName)).toBeVisible();
  await expect(page.getByRole('heading', { name: typeName })).toBeVisible();
  await expect(page.getByText('2포트 · 1×2 · 비활성 1').first()).toBeVisible();
  await expect(page.getByText('250 × — × 400 mm')).toBeVisible();
  await expect(page.getByRole('button', { name: 'A2 사용 안 함' })).toBeVisible();
  await expect(page.getByText('정격 출력')).toBeVisible();
  await expect(page.getByText('7.5 kW', { exact: true })).toBeVisible();

  // Editing a type happens inline on the card: change dimensions and specs, then save. The
  // port array is edited here too, since port count and cell layout change only on the type
  // (ADR-066).
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  await expect(page.getByTestId('cell-array-cols')).toHaveValue('2');
  await page.getByLabel('깊이 D (mm)').fill('300');
  await page.getByTestId('type-spec-editor').getByLabel('정격 출력').fill('11');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByText('저장되었습니다.')).toBeVisible();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await expect(page.getByText('250 × 300 × 400 mm')).toBeVisible();
  // Spec values read with their unit.
  await expect(page.getByText('11 kW', { exact: true })).toBeVisible();
  const afterEdit = (await (await request.get(`/api/v1/equipment-types/${typeId}`, auth)).json()) as {
    depth_mm: number | null;
    spec: Record<string, unknown>;
    ports: { cells: unknown[] };
  };
  expect(afterEdit.depth_mm).toBe(300);
  expect(afterEdit.spec).toMatchObject({ rated_power_kw: 11, connector_type: 'CCS', auto_docking: true });
  expect(afterEdit.ports.cells.length).toBe(2);

  // Batch-add instances: the asset-number prefix is prefilled from the settings default.
  await page.getByRole('button', { name: '추가' }).last().click();
  await expect(dialog.getByText('개체 추가 · ')).toBeVisible();
  const prefixField = dialog.getByLabel('자산번호 접두어');
  await expect(prefixField).toHaveValue('EQP-');
  await expect(dialog.getByRole('link', { name: '설정', exact: true })).toBeVisible();
  await prefixField.fill(prefix);
  await dialog.getByLabel('수량').fill('2');
  await expect(dialog.getByTestId('batch-preview')).toContainText(unitNames[1]);
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(dialog).toBeHidden();
  for (const name of unitNames) {
    await expect(rowByName(page, name)).toBeVisible();
  }
  // Right after registration an instance is unplaced; the layout editor decides its position.
  await expect(rowByName(page, unitNames[0]).getByText('미배치')).toBeVisible();
  // It stays visible with the unplaced filter on (the server's `placed=false` filter).
  await page.getByRole('button', { name: '미배치', exact: true }).click();
  await expect(rowByName(page, unitNames[0])).toBeVisible();
  await page.getByRole('button', { name: '전체', exact: true }).click();

  // Selecting an instance opens the equipment-properties card (a right drawer in a narrow
  // window). Swap type is a header button whose candidates are real types of the same kind
  // (the shared swap dialog, ADR-069).
  await rowByName(page, unitNames[0]).click();
  const card = page.getByTestId('equipment-unit-card');
  await expect(card).toBeVisible();
  await card.getByRole('button', { name: '타입 교체' }).click();
  const swapDialog = page.getByRole('dialog', { name: '타입 교체' });
  await expect(swapDialog).toBeVisible();
  await swapDialog.getByRole('button', { name: '취소' }).click();
  await expect(swapDialog).toBeHidden();
  // The instance owns its ports (ADR-066); registration filled them from the type's array
  // (1×2, A2 disabled, Out, offset). A cell-layout type shows them as grid cells that show
  // only the key, with direction and enabled state in the tooltip. The edit goes to the
  // selected port's detail.
  const portRows = card.getByTestId('equipment-port-row');
  await expect(portRows).toHaveCount(2);
  await expect(card.getByText('2포트 · 비활성 1')).toBeVisible();
  await expect(portRows.nth(1)).toHaveAttribute('title', /출고/);
  await expect(portRows.nth(1)).toHaveAttribute('title', /사용 안 함/);
  // The type decides the port count (ADR-066); an instance only edits values, never adds or removes ports.
  await expect(card.getByRole('button', { name: '+ 포트' })).toHaveCount(0);
  await expect(card.getByRole('button', { name: '삭제', exact: true })).toHaveCount(0);
  await card.getByTestId('unit-card-edit').click();
  await portRows.nth(0).click();
  const portDetail = card.getByTestId('equipment-port-selected');
  await portDetail.getByLabel('별칭').fill('좌측 입고');
  // The comm ID field shows only when the protocol medium is RF; for IR, facing each other is the address.
  await expect(portDetail.getByLabel('통신 ID')).toBeHidden();
  await portDetail.getByRole('combobox', { name: '규약' }).click();
  await page.getByRole('option', { name: /프로브 표준 이재 RF/ }).click();
  await portDetail.getByLabel('통신 ID').fill('STK-A1');
  // The robot runs the handshake; the fleet choice waits until the fleet runs a port's protocol.
  const executor = portDetail.getByRole('radiogroup', { name: '실행 주체' });
  await expect(executor.getByRole('radio', { name: '로봇' })).toHaveAttribute('aria-checked', 'true');
  await expect(executor.getByRole('radio', { name: '관제' })).toBeDisabled();
  await portDetail.getByLabel('재시도 횟수').fill('2');
  await portDetail.getByLabel('일시정지 한도').fill('90');
  // The instance also holds direction and offset; the layout editor only reads them.
  await portDetail.getByRole('combobox', { name: '방향' }).click();
  await page.getByRole('option', { name: '입고' }).click();
  await portDetail.getByLabel('오프셋 X').fill('120');
  await portDetail.getByLabel('오프셋 Z').fill('900');
  await card.getByTestId('edit-toggle-save').click();
  await expect(card.getByTestId('edit-toggle-save')).toBeHidden();
  await expect(card.getByText('2포트 · 비활성 1')).toBeVisible();
  // Close the card; as a drawer it covers the list behind it.
  await card.getByRole('button', { name: '닫기' }).click();
  await expect(card).toBeHidden();

  // API: an instance points at its type and reads kind and type name from it.
  const unitList = (await (
    await request.get(`/api/v1/equipments?filter[type_id]=${typeId}`, auth)
  ).json()) as {
    items: Array<{
      name: string;
      type_id: string;
      type_name: string;
      equipment_type: string;
      placed: boolean;
      ports: Array<{
        id: string;
        label?: string;
        comm_id?: string;
        enabled?: boolean;
        direction?: string;
        contact_offset?: { x: number; y: number; z: number };
        direct_comm?: { protocol_id: string; executor?: string; retries?: number; pause_limit_s?: number };
      }>;
    }>;
  };
  expect(unitList.items.map((u) => u.name).sort()).toEqual(unitNames);
  const edited = unitList.items.find((u) => u.name === unitNames[0]);
  expect(edited?.ports.map((p) => p.id)).toEqual(['A1', 'A2']);
  expect(edited?.ports[1].enabled).toBe(false);
  // The direction and offset declared on the type's cell were copied to the instance port at registration.
  expect(edited?.ports[1]).toMatchObject({ direction: 'Out', contact_offset: { x: 0, y: -300, z: 900 } });
  expect(edited?.ports[0]).toMatchObject({
    label: '좌측 입고',
    comm_id: 'STK-A1',
    direction: 'In',
    contact_offset: { x: 120, y: 0, z: 900 },
  });
  expect(edited?.ports[0].direct_comm?.protocol_id).toBeTruthy();
  // The robot is the default and is never written; the retries are.
  expect(edited?.ports[0].direct_comm).toMatchObject({ retries: 2, pause_limit_s: 90 });
  expect(edited?.ports[0].direct_comm?.executor).toBeUndefined();
  expect(unitList.items[0]).toMatchObject({ type_id: typeId, type_name: typeName, equipment_type: 'Charger', placed: false });

  // Delete protection: a type with instances answers 409.
  const blocked = await request.delete(`/api/v1/equipment-types/${typeId}`, auth);
  expect(blocked.status()).toBe(409);

  // Cleanup: delete the instances, then the type.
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
 * The robot models a charger type charges (`spec.charge_models`): the fleet sends a robot to no
 * charger whose list leaves its model out. A list of none charges nobody, and no list at all charges
 * everybody, so the two must not read alike or turn into each other on a save.
 */
test('charger type - the robot models it charges are picked by name, and the robot model leads back to it', async ({
  page,
  request,
  cleanup,
}) => {
  const [typeName, oldType, unitName] = ['e2e-charge-models-type', 'e2e-charge-models-old', 'e2e-charge-models-unit'];
  const bareType = 'e2e-charge-models-bare';
  const [amr, arm] = ['e2e-charge-amr', 'e2e-charge-arm'];
  cleanup.track('equipments', unitName);
  cleanup.track('equipment-types', typeName);
  cleanup.track('equipment-types', oldType);
  cleanup.track('equipment-types', bareType);
  cleanup.track('robot-models', amr);
  cleanup.track('robot-models', arm);
  await cleanup.reclaim();
  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const post = async (path: string, data: unknown) => {
    const res = await request.post(`/api/v1${path}`, { ...auth, data });
    expect(res.status(), await res.text()).toBe(201);
    return ((await res.json()) as { id: string }).id;
  };
  const found = async (path: string, name: string) =>
    ((await (await request.get(`/api/v1${path}?filter[name]=${encodeURIComponent(name)}`, auth)).json()) as {
      items: { id: string; spec: Record<string, unknown> }[];
    }).items[0];
  const manufacturer_id = (await found('/organizations', SEED.organization)).id;
  const amrId = await post('/robot-models', { name: amr, robot_kind: 'amr', manufacturer_id });
  await post('/robot-models', { name: arm, robot_kind: 'cobot', manufacturer_id });
  await post('/equipment-types', { name: oldType, kind: 'Charger', manufacturer_id, spec: { rated_power_kw: 3 } });
  const bareId = await post('/equipment-types', { name: bareType, kind: 'Charger', spec: { charge_models: [] } });

  await page.goto('/master/equipments');
  await page.getByRole('button', { name: '추가' }).first().click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('타입 이름').fill(typeName);
  await dialog.getByRole('combobox', { name: /종류/ }).click();
  await page.getByRole('option', { name: '충전기', exact: true }).click();
  await dialog.getByLabel('제조사').click();
  await page.getByRole('option', { name: SEED.organization }).click();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  // A new charger has a list from the start, and says that nobody is on it.
  const field = page.getByRole('combobox', { name: '충전 가능한 로봇 모델' });
  await expect(field).toBeVisible();
  await expect(page.locator('[data-charge-models="none"]')).toHaveText('아직 충전할 수 있는 로봇이 없음');
  expect((await found('/equipment-types', typeName)).spec).toEqual({ charge_models: [] });

  // An arm does not drive to a charger, so it is not offered.
  await field.fill('e2e-charge-');
  await expect(page.getByRole('option', { name: amr })).toBeVisible();
  await expect(page.getByRole('option', { name: arm })).toHaveCount(0);
  await page.getByRole('option', { name: amr }).click();
  await page.getByTestId('type-spec-editor').getByLabel('정격 출력').fill('7');
  // Nothing of this type is installed, so there is no solution to promote.
  await expect(page.getByTestId('edit-toggle-note')).toHaveCount(0);
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await expect(page.locator('[data-charge-models="listed"]')).toHaveText(amr);
  const saved = await found('/equipment-types', typeName);
  expect(saved.spec).toMatchObject({ rated_power_kw: 7, charge_models: [amrId] });

  // The robot model says which chargers take it, and leads to the type that says so.
  await post('/equipments', { name: unitName, type_id: saved.id });
  await page.goto('/master/robots');
  await page.getByPlaceholder('모델명으로 검색…').fill(amr);
  await rowByName(page, amr).click();
  const chargers = page.locator('[data-model-chargers="listed"]');
  await expect(chargers.getByRole('link', { name: `${oldType} (0대)` })).toBeVisible();
  await chargers.getByRole('link', { name: `${typeName} (1대)` }).click();
  await expect(page.getByRole('heading', { name: typeName })).toBeVisible();

  // Taken off again, the list stays as one of none, and the save bar says when the fleet hears of it.
  await page.getByTestId('detail-edit').click();
  await field.press('Backspace');
  await expect(page.locator('[data-charge-models="none"]')).toBeVisible();
  await expect(page.getByTestId('edit-toggle-note')).toHaveText('로봇 모델 목록은 솔루션을 다시 승격해야 관제에 적용됩니다');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await expect(page.locator('[data-charge-models="none"]')).toBeVisible();
  expect((await found('/equipment-types', typeName)).spec.charge_models).toEqual([]);

  // A type without a list reads as every model, and stays without one when something else is saved.
  await page.getByPlaceholder('타입 이름으로 검색…').fill(oldType);
  await rowByName(page, oldType).click();
  await expect(page.locator('[data-charge-models="all"]')).toHaveText('모든 모델');
  await page.getByTestId('detail-edit').click();
  await page.getByTestId('type-spec-editor').getByLabel('정격 출력').fill('4');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  const old = await found('/equipment-types', oldType);
  expect(old.spec.rated_power_kw).toBe(4);
  expect(old.spec).not.toHaveProperty('charge_models');

  // Registered without a maker or a rated power, it takes a model all the same, and nothing else is filled in for it.
  await page.goto(`/master/equipments?type=${bareId}`);
  await page.getByTestId('detail-edit').click();
  await field.fill(amr);
  await page.getByRole('option', { name: amr }).click();
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  expect((await found('/equipment-types', bareType)).spec).toEqual({ charge_models: [amrId] });
  // With another field changed as well, the card asks for what it needs as before.
  await page.getByTestId('detail-edit').click();
  await page.getByLabel('폭 W (mm)').fill('500');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('type-spec-editor').getByText('필수 항목입니다')).toBeVisible();
});

/** Sites register chargers under the generic type, so its list has to be open though the type is not. */
test('generic charger type - only the robot models it charges are edited, and the rest is saved as it was', async ({
  page,
  request,
  cleanup,
}) => {
  const amr = 'e2e-charge-generic-amr';
  cleanup.track('robot-models', amr);
  await cleanup.reclaim();
  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const model = await request.post('/api/v1/robot-models', { ...auth, data: { name: amr, robot_kind: 'amr' } });
  expect(model.status(), await model.text()).toBe(201);
  const amrId = ((await model.json()) as { id: string }).id;
  type Stored = { id: string; name: string; kind: string; spec: Record<string, unknown> } & Record<string, unknown>;
  const listed = (await (await request.get('/api/v1/equipment-types?filter[is_system]=true&filter[kind]=Charger', auth)).json()) as {
    items: Stored[];
  };
  const before = listed.items[0];
  const read = async () => (await (await request.get(`/api/v1/equipment-types/${before.id}`, auth)).json()) as Stored;
  try {
    await page.goto('/master/equipments');
    await genericRowByName(page, '충전기').click();
    await page.getByTestId('detail-edit').click();
    await expect(page.getByTestId('type-spec-editor')).toHaveCount(0);
    await expect(page.getByLabel('폭 W (mm)')).toHaveCount(0);
    await expect(page.getByRole('heading', { name: '충전기', exact: true })).toBeVisible();
    await page.getByRole('combobox', { name: '충전 가능한 로봇 모델' }).fill(amr);
    await page.getByRole('option', { name: amr }).click();
    await page.getByTestId('edit-toggle-save').click();
    await expect(page.getByTestId('detail-editing')).toBeHidden();
    const after = await read();
    expect(after.spec.charge_models).toContain(amrId);
    const rest = ({ spec, updated_at, ...row }: Stored) => [row, { ...spec, charge_models: null }, typeof updated_at];
    expect(rest(after)).toEqual(rest(before));
  } finally {
    // The seeded row is every other spec's too.
    const { name, kind, manufacturer_id, spec, ports, width_mm, depth_mm, height_mm } = before;
    const res = await request.put(`/api/v1/equipment-types/${before.id}`, {
      ...auth,
      data: { name, kind, manufacturer_id, spec, ports, width_mm, depth_mm, height_mm },
    });
    expect(res.status(), await res.text()).toBe(200);
  }
});

/**
 * A name search typed while an inline save is out still narrows the list once the save is done.
 *
 * The save reloads the list after it writes. That reload has to read the list under the search, not
 * under the query the save began with: the older query, sent last, would win over the search and
 * leave the box reading a name above every row, with a new type out of sight on a later page. The
 * edit read the save starts with is held until the search request has gone out, so the order is the
 * same on every run.
 */
test('a name search typed while an inline save is out still narrows the list', async ({ page, cleanup }) => {
  const typeName = 'e2e-search-during-save-type';
  cleanup.track('equipment-types', typeName);
  await cleanup.reclaim();
  await page.goto('/master/equipments');
  await page.getByRole('button', { name: '추가' }).first().click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('타입 이름').fill(typeName);
  await dialog.getByRole('combobox', { name: /종류/ }).click();
  await page.getByRole('option', { name: '충전기', exact: true }).click();
  await dialog.getByLabel('제조사').click();
  await page.getByRole('option', { name: SEED.organization }).click();
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByTestId('detail-editing')).toBeVisible();

  let searchSent!: () => void;
  const searched = new Promise<void>((resolve) => (searchSent = resolve));
  page.on('request', (request) => {
    const url = decodeURIComponent(request.url());
    if (url.includes('/api/v1/equipment-types?') && url.includes(`filter[name]=${typeName}`)) searchSent();
  });
  await page.route(/\/api\/v1\/equipment-types\/[0-9a-f-]{36}$/, async (route) => {
    if (route.request().method() === 'GET') await searched;
    await route.continue();
  });

  const specEditor = page.getByTestId('type-spec-editor');
  await specEditor.getByLabel('정격 출력').fill('7.5');
  await specEditor.getByLabel('지원 로봇 전압').fill('24');
  await page.getByTestId('edit-toggle-save').click();
  await page.getByPlaceholder('타입 이름으로 검색…').fill(typeName);
  await expect(page.getByText('저장되었습니다.')).toBeVisible();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  // The seeded charger sits on the first page of the whole list, so it shows only if the search was lost.
  await expect(rowByName(page, typeName)).toBeVisible();
  await expect(genericRowByName(page, '충전기')).toHaveCount(0);
});

/**
 * The cell grid is one matrix with multi-select.
 *
 * Levels are the left head column (higher levels on top) and columns the top head row;
 * clicking either selects that whole level or column. Cells select with shift for a range,
 * ctrl for several and drag for an area. With several selected, one set of properties goes
 * to all of them, and the alias row is removed since each cell has its own name.
 */
test('cell grid: level and column heads, shift range, ctrl multi, drag area, batch edit', async ({ page, cleanup }) => {
  // The port array is edited on the type card (the add dialog takes only the required three):
  // create a type, work the grid on the open edit card, then cancel. Cleanup removes the type.
  const typeName = 'e2e-cell-grid-type';
  cleanup.track('equipment-types', typeName);
  await cleanup.reclaim();
  await page.goto('/master/equipments');
  await page.getByRole('button', { name: '추가' }).first().click();
  const addDialog = page.getByRole('dialog');
  await expect(addDialog.getByText('설비 타입 추가')).toBeVisible();
  await addDialog.getByLabel('타입 이름').fill(typeName);
  await addDialog.getByRole('combobox', { name: /종류/ }).click();
  await page.getByRole('option', { name: '충전기', exact: true }).click();
  await addDialog.getByLabel('제조사').click();
  await page.getByRole('option', { name: SEED.organization }).click();
  await addDialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(addDialog).toBeHidden();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  // The grid lives on the card being edited; the page has only this one cell array.
  const dialog = page;

  // 1 row × 3 columns × 2 levels: two lines (level 2, level 1) and three columns. One add row
  // turns 0×0×0 into 1×1×1; then add two columns and one level.
  await dialog.getByRole('button', { name: '행 추가' }).click();
  for (let i = 0; i < 2; i += 1) await dialog.getByRole('button', { name: '열 추가' }).click();
  await dialog.getByRole('button', { name: '단 추가' }).click();

  const grid = dialog.getByTestId('cell-array-layout');
  const selected = dialog.getByTestId('cell-array-selected');
  const cell = (id: string) => grid.getByRole('button', { name: id, exact: true });
  // Line heads put the higher level on top.
  await expect(dialog.getByTestId('cell-row-head').first()).toHaveText('2단');

  // One cell.
  await cell('A1-L1').click();
  await expect(selected).toContainText('A1-L1');

  // Ctrl multi: add a cell that is not adjacent.
  await cell('A3-L1').click({ modifiers: ['ControlOrMeta'] });
  await expect(selected).toContainText('2개 선택');
  // Each cell has its own alias, so there is no value to overwrite them all with; the row is
  // removed rather than disabled. A disabled field makes a person hunt for the reason, while
  // the row coming back when one cell is selected explains itself.
  await expect(dialog.getByLabel('별칭')).toHaveCount(0);
  await cell('A3-L1').click({ modifiers: ['ControlOrMeta'] });
  await expect(selected).toContainText('A1-L1');
  await expect(dialog.getByLabel('별칭')).toBeEnabled();
  await cell('A3-L1').click({ modifiers: ['ControlOrMeta'] });
  await expect(selected).toContainText('2개 선택');

  // Shift range: from the anchor (A1-L1) to A3-L1.
  await cell('A1-L1').click();
  await cell('A3-L1').click({ modifiers: ['Shift'] });
  await expect(selected).toContainText('3개 선택');

  // Heads: a whole level and a whole column.
  await dialog.getByTestId('cell-row-head').first().click();
  await expect(selected).toContainText('3개 선택');
  await dialog.getByTestId('cell-col-head').first().click();
  await expect(selected).toContainText('2개 선택');

  // Drag area: A1-L2 to A2-L1 covers four cells.
  await cell('A1-L2').hover();
  await page.mouse.down();
  await cell('A2-L1').hover();
  await page.mouse.up();
  await expect(selected).toContainText('4개 선택');

  // Batch edit: disable the four selected cells at once.
  await dialog.getByRole('switch', { name: '사용' }).click();
  for (const id of ['A1-L2', 'A2-L2', 'A1-L1', 'A2-L1']) {
    await expect(cell(`${id} 사용 안 함`)).toBeVisible();
  }
  // Cells not selected are unchanged.
  await expect(cell('A3-L1')).toBeVisible();

  await page.getByTestId('edit-toggle-bar').getByRole('button', { name: '취소' }).click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
});

test('port protocol - stages past the fork take one timeout for every branch, and a save keeps the rest of the unit', async ({
  page,
  request,
  cleanup,
}) => {
  const typeName = 'e2e-forked-stocker';
  const unitName = 'e2e-forked-stocker-1';
  cleanup.track('equipments', unitName);
  cleanup.track('equipment-types', typeName);
  await cleanup.reclaim();
  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const items = async <T,>(path: string) => ((await (await request.get(`/api/v1/${path}`, auth)).json()) as { items: T[] }).items;
  const protocol = (
    await items<{ id: string; name: string; body: { stages: unknown[] } }>('protocols?page_size=100')
  ).find((p) => p.name === 'Probe standard bidirectional RF')!;
  // Two shared stages; the fork goes on from number 2.
  expect(protocol.body.stages).toHaveLength(2);
  const ports = { rows: 1, cols: 1, levels: 1, cells: [{ id: 'A1', row: 0, col: 0, level: 0, enabled: true }] };
  const type = await request.post('/api/v1/equipment-types', { ...auth, data: { name: typeName, kind: 'Workstation', spec: {}, ports } });
  expect(type.status(), await type.text()).toBe(201);
  const direct_comm = { protocol_id: protocol.id, retries: 2, pause_limit_s: 90, timeout_overrides: { '0': 15, '4': 77 } };
  const unit = await request.post('/api/v1/equipments', {
    ...auth,
    data: {
      name: unitName,
      type_id: ((await type.json()) as { id: string }).id,
      ports: [{ id: 'A1', label: 'inlet', comm_id: 'STK-9', direction: 'In', contact_offset: { x: 10, y: 0, z: 900 }, direct_comm }],
    },
  });
  expect(unit.status(), await unit.text()).toBe(201);
  const { id } = (await unit.json()) as { id: string };
  const port = async () =>
    ((await (await request.get(`/api/v1/equipments/${id}`, auth)).json()) as { ports: Record<string, unknown>[] }).ports[0];
  const before = await port();
  expect(before.direct_comm).toMatchObject(direct_comm);

  await page.goto('/master/equipments');
  await page.getByPlaceholder('타입 이름으로 검색…').fill(typeName);
  await rowByName(page, typeName).click();
  await rowByName(page, unitName).click();
  const card = page.getByTestId('equipment-unit-card');
  await card.getByTestId('equipment-port-row').first().click();
  // Read, the port says what it sets apart from its protocol.
  const read = card.getByTestId('equipment-port-selected');
  await expect(read).toContainText('프로브 표준 양방향 RF');
  await expect(read).toContainText('77 s');
  await expect(read).toContainText('90 s');
  // A workstation has no spec fields of its own, and its units are edited all the same.
  await card.getByTestId('unit-card-edit').click();
  const timeouts = card.getByTestId('port-protocol-timeouts');
  const lines = timeouts.getByTestId('port-protocol-timeout-row');
  await expect(lines).toHaveCount(11);
  await expect(timeouts.getByText('갈래 뒤 단계')).toBeVisible();
  // Where the branches differ, each says its own stage beside the one field.
  await expect(lines.nth(4)).toContainText('적재 · ');
  await expect(lines.nth(4)).toContainText('이재 · ');
  await expect(lines.nth(4).getByRole('spinbutton')).toHaveValue('77');
  await lines.nth(2).getByRole('spinbutton').fill('240');
  await lines.nth(4).getByRole('spinbutton').fill('');
  await card.getByTestId('edit-toggle-save').click();
  await expect(card.getByTestId('edit-toggle-save')).toBeHidden();
  expect(await port()).toEqual({
    ...before,
    direct_comm: { ...(before.direct_comm as object), timeout_overrides: { '0': 15, '2': 240 } },
  });
});

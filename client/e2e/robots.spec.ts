import { expect, test } from './fixtures';
import { apiToken, rowByName } from './helpers';
import { SEED } from './seed-data';

/**
 * Robot pattern B (reference + instance) live-server e2e. Assumptions and helpers: ./helpers.ts.
 *
 * Flow: add a model (the required three: model name, manufacturer, kind) → the card opens
 * in edit mode; fill the rest (drive, dimensions, capability chips, the payload slot cell
 * array: add rows and columns, cell alias, enabled) and save → factsheet (kind chip, slot
 * grid) and the instance sub-list → batch add (the prefix is prefilled; quantity 2) → list
 * shows serial, software line, "unplaced" and the operations deep link → API confirms
 * binding and the cell array → swap model → cleanup.
 *
 * Success is judged by the dialog closing and the row appearing rather than by toasts:
 * back-to-back creates stack success toasts, which makes text matches ambiguous (strict
 * mode).
 */

test('robot model to instance master-detail, cell array and batch add', async ({ page, request, cleanup }) => {
  const model = 'e2e-amr';
  const prefix = 'e2e-SN-';
  const serials = [`${prefix}1`, `${prefix}2`];
  // Fixed names, so first remove rows a crashed previous run left behind.
  for (const serial of serials) cleanup.track('robot-instances', serial);
  cleanup.track('robot-models', model);
  await cleanup.reclaim();
  await page.goto('/master/robots');
  await expect(page.getByRole('heading', { name: '로봇', exact: true })).toBeVisible();
  const dialog = page.getByRole('dialog');

  // Adding a model (reference) takes only the required three.
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('로봇 모델 추가')).toBeVisible();
  await dialog.getByLabel('모델명').fill(model);
  // Kind is a single combo that starts on "choose"; Add waits until it and the manufacturer are picked.
  await expect(dialog.getByRole('combobox', { name: /로봇 종류/ })).toHaveText('고르기…');
  await expect(dialog.getByRole('button', { name: '추가', exact: true })).toBeDisabled();
  await dialog.getByRole('combobox', { name: /로봇 종류/ }).click();
  await page.getByRole('option', { name: 'AMR', exact: true }).click();
  // The manufacturer is an organization pick, not free text (ADR-030).
  await dialog.getByLabel('제조사').click();
  await page.getByRole('option', { name: SEED.organization }).click();
  // The other fields are not in the add form; they are edited on the card after creation.
  await expect(dialog.getByLabel('폭 W (mm)')).toHaveCount(0);
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();

  // The new model's card opens in edit mode; fill the rest and save.
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  await expect(page.getByRole('textbox', { name: '모델명', exact: true })).toHaveValue(model);
  // The kind decides the drive: picking a cobot locks the field, and back on AMR the four mobile drives show.
  await page.getByRole('combobox', { name: /로봇 종류/ }).click();
  await page.getByRole('option', { name: '협동로봇' }).click();
  // The lock reason is a tooltip, not a line under the field.
  await expect(page.getByText('고정형은 구동 방식이 없습니다')).toHaveCount(0);
  await page.getByTestId('robot-drive').locator('xpath=ancestor::span[1]').hover();
  await expect(page.getByRole('tooltip')).toHaveText('고정형은 구동 방식이 없습니다');
  await page.getByRole('combobox', { name: /로봇 종류/ }).click();
  await page.getByRole('option', { name: 'AMR', exact: true }).click();
  await page.getByRole('combobox', { name: '구동 방식' }).click();
  await page.getByRole('option', { name: '메카넘' }).click();
  await page.getByLabel('폭 W (mm)').fill('900');
  await page.getByLabel('최대 적재 (kg)').fill('150');
  // The numeric keypad hint sits on the <input> itself, not on the wrapper.
  await expect(page.getByLabel('최대 적재 (kg)')).toHaveAttribute('inputmode', 'decimal');
  // Battery and comm offer the catalogue and take anything typed: one picked from the list, one typed.
  await page.getByRole('combobox', { name: '배터리' }).click();
  await page.getByRole('option', { name: 'LiFePO₄ 48V' }).click();
  await page.getByRole('combobox', { name: '통신' }).fill('Wi-Fi 6E');
  // Prefix precedence is model > global setting; a prefix on the model prefills the batch add.
  await page.getByLabel('시리얼 접두어').fill('e2e-M-');
  // Payload slots become a cell array only when multi-load is on, starting at 1×2 the moment
  // it turns on. A cell is disabled, not deleted.
  await expect(page.getByText('자리 1 — 한 번에 하나만 싣습니다')).toBeVisible();
  await page.getByRole('switch', { name: '다중 적재' }).click();
  await expect(page.getByTestId('cell-array-cols')).toHaveValue('2');
  // A robot's load slots stop at four levels (and eight rows and columns); typing more holds the limit.
  await page.getByTestId('cell-array-levels').fill('9');
  await expect(page.getByTestId('cell-array-levels')).toHaveValue('4');
  await expect(page.getByRole('button', { name: '단 추가' })).toBeDisabled();
  await page.getByTestId('cell-array-levels').fill('1');
  await expect(page.getByTestId('cell-array-levels')).toHaveValue('1');
  await page.getByRole('button', { name: 'A2', exact: true }).click();
  await page.getByLabel('별칭').fill('오른쪽');
  await page.getByRole('switch', { name: '사용' }).click();
  await expect(page.getByText('비활성 1', { exact: true })).toBeVisible();
  // The catalogue decides the vocabulary (ADR-038; a string outside it gets 422). One comes
  // from the catalogue and one from the `x-` vendor extension to cover both paths.
  const caps = page.getByRole('combobox', { name: '능력', exact: true });
  await caps.fill('navigation');
  await caps.press('Enter');
  await caps.fill('x-probe-tow');
  await caps.press('Enter');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();

  // Detail (factsheet, slot grid, instance section).
  await page.getByPlaceholder('모델명으로 검색…').fill(model);
  await expect(rowByName(page, model)).toBeVisible();
  await expect(page.getByRole('heading', { name: model })).toBeVisible();
  await expect(page.getByRole('tab', { name: /^개체/ })).toBeVisible();
  await expect(page.getByText('비활성 1', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'A2 사용 안 함' })).toBeVisible();

  // Batch-add instances: the prefix is prefilled from the model (model > global setting).
  // settings.spec briefly changes the global setting from another worker, so expect the model
  // prefix; that is also the precedence check.
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  // The model's serial prefix is an engineering fact, folded under "more properties".
  await page.getByTestId('detail-advanced-toggle').click();
  await expect(page.getByText('e2e-M-', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: '추가' }).last().click();
  await expect(dialog.getByText('개체 추가 · ')).toBeVisible();
  const prefixField = dialog.getByLabel('시리얼 접두어');
  await expect(prefixField).toHaveValue('e2e-M-');
  await prefixField.fill(prefix);
  await dialog.getByLabel('수량').fill('2');
  await expect(dialog.getByLabel('수량')).toHaveAttribute('inputmode', 'numeric');
  await expect(dialog.getByTestId('batch-preview')).toContainText(serials[1]);
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(dialog).toBeHidden();

  // Instance rows: serial, software line, "unplaced", the operations deep link and the software link.
  for (const serial of serials) {
    await expect(rowByName(page, serial)).toBeVisible();
  }
  const first = rowByName(page, serials[0]);
  await expect(first.getByText('소프트웨어 미설치')).toBeVisible();
  await expect(first.getByText('미배치')).toBeVisible();
  // The link names the robot by its instance id; the serial can change.
  await expect(first.getByRole('link', { name: '운영' })).toHaveAttribute('href', /\/fleet\?robot=[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/);
  await expect(first.getByRole('link', { name: '소프트웨어에서 관리' })).toBeVisible();

  // Editing happens inside the card: the row has no edit icon, and the header edit button turns the card body into a form.
  await expect(rowByName(page, model).getByRole('button', { name: '편집' })).toHaveCount(0);
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  // The edit form reopens the saved cell array as is.
  await expect(page.getByText('비활성 1', { exact: true })).toBeVisible();
  await page.getByTestId('edit-toggle-bar').getByRole('button', { name: '취소' }).click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await expect(page.getByRole('tab', { name: /^개체/ })).toBeVisible();
  await expect(rowByName(page, serials[0])).toBeVisible();

  // API check: kind, cell array, binding.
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
      serial_prefix: string | null;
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
  expect(created.serial_prefix).toBe('e2e-M-');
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

  // Swap model (ADR-069): move an instance to another model of the same kind. Only the same
  // kind (AMR) is offered, so the forklift model is not listed.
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
  // Before a pick, the primary button is disabled and asks to choose a model.
  await expect(dialog.getByRole('button', { name: '모델을 고르세요' })).toBeDisabled();
  await dialog.getByRole('radio', { name: otherModel }).click();
  await dialog.getByRole('button', { name: '모델 교체' }).click();
  await expect(dialog).toBeHidden();
  // This panel shows only the current model's instances, so the moved instance leaves the list.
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

  // Cleanup: the remaining instance (model stays selected) → delete the model. The cleanup
  // fixture removes the moved instance and the two extra models by name.
  await rowByName(page, serials[1]).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, serials[1])).toHaveCount(0);

  await rowByName(page, model).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, model)).toHaveCount(0);
});

/**
 * Saving a model from its card keeps what each slot takes (ADR-086 D1): the form does not
 * edit slot payload types yet, so every path through it must carry them as read.
 */
test('saving a robot model keeps the payload types its slots take', async ({ page, request, cleanup }) => {
  const single = 'e2e-amr-slot-one';
  const multi = 'e2e-amr-slot-two';
  cleanup.track('robot-models', single);
  cleanup.track('robot-models', multi);
  await cleanup.reclaim();
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const payloadRes = await request.get(`/api/v1/payloads?filter[name]=${encodeURIComponent(SEED.payload)}`, auth);
  const payloadId = ((await payloadRes.json()) as { items: Array<{ id: string }> }).items[0].id;
  // The card's form requires a manufacturer before it saves.
  const orgRes = await request.get(`/api/v1/organizations?filter[name]=${encodeURIComponent(SEED.organization)}`, auth);
  const manufacturerId = ((await orgRes.json()) as { items: Array<{ id: string }> }).items[0].id;
  const slot = (id: string, col: number) => ({ id, row: 0, col, level: 0, enabled: true, payload_ids: [payloadId] });
  for (const [name, multiLoad, cells] of [
    [single, false, [slot('A1', 0)]],
    [multi, true, [slot('A1', 0), slot('A2', 1)]],
  ] as const) {
    const res = await request.post('/api/v1/robot-models', {
      ...auth,
      data: {
        name,
        robot_kind: 'amr',
        manufacturer_id: manufacturerId,
        multi_load: multiLoad,
        payload_slots: { rows: 1, cols: cells.length, levels: 1, cells },
      },
    });
    expect(res.status()).toBe(201);
  }
  type Slots = { rows: number; cols: number; levels: number; cells: Array<{ id: string; payload_ids?: string[] }> };
  const slotsOf = async (name: string) => {
    const res = await request.get(`/api/v1/robot-models?filter[name]=${encodeURIComponent(name)}`, auth);
    return ((await res.json()) as { items: Array<{ payload_slots: Slots }> }).items[0].payload_slots;
  };
  const editAndSave = async (name: string, change: () => Promise<void>) => {
    // Clicking the selected row again clears the selection, so pick the model only when another is open.
    if (!(await page.getByRole('heading', { name }).isVisible())) {
      await page.getByPlaceholder('모델명으로 검색…').fill(name);
      await rowByName(page, name).click();
    }
    await expect(page.getByRole('heading', { name })).toBeVisible();
    await page.getByTestId('detail-edit').click();
    await expect(page.getByTestId('detail-editing')).toBeVisible();
    await change();
    await page.getByTestId('edit-toggle-save').click();
    await expect(page.getByTestId('detail-editing')).toBeHidden();
  };
  await page.goto('/master/robots');

  // An edit that does not touch the slots leaves them as they were.
  await editAndSave(single, () => page.getByLabel('폭 W (mm)').fill('901'));
  expect((await slotsOf(single)).cells).toEqual([expect.objectContaining({ id: 'A1', payload_ids: [payloadId] })]);

  // Turning multi-load on grows the one slot; the slot it had keeps its payload types.
  await editAndSave(single, () => page.getByRole('switch', { name: '다중 적재' }).click());
  const grown = await slotsOf(single);
  expect(grown.cells.map((c) => [c.id, c.payload_ids ?? []])).toEqual([
    ['A1', [payloadId]],
    ['A2', []],
  ]);

  // Turning it off leaves one slot that takes what the model took.
  await editAndSave(multi, () => page.getByRole('switch', { name: '다중 적재' }).click());
  const collapsed = await slotsOf(multi);
  expect(collapsed).toMatchObject({ rows: 1, cols: 1, levels: 1 });
  expect(collapsed.cells).toEqual([expect.objectContaining({ id: 'A1', payload_ids: [payloadId] })]);
});

/**
 * Each slot names the payload types it takes (ADR-086 D1): empty takes any, one pick can be
 * copied to every slot, and the factsheet reads what the model takes between its slots.
 */
test('picking the payload types each robot model slot takes', async ({ page, request, cleanup }) => {
  const single = 'e2e-amr-pick-one';
  const multi = 'e2e-amr-pick-two';
  cleanup.track('robot-models', single);
  cleanup.track('robot-models', multi);
  await cleanup.reclaim();
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const payloadRes = await request.get(`/api/v1/payloads?filter[name]=${encodeURIComponent(SEED.payload)}`, auth);
  const payloadId = ((await payloadRes.json()) as { items: Array<{ id: string }> }).items[0].id;
  const orgRes = await request.get(`/api/v1/organizations?filter[name]=${encodeURIComponent(SEED.organization)}`, auth);
  const manufacturerId = ((await orgRes.json()) as { items: Array<{ id: string }> }).items[0].id;
  for (const [name, cols] of [
    [single, 1],
    [multi, 2],
  ] as const) {
    const res = await request.post('/api/v1/robot-models', {
      ...auth,
      data: {
        name,
        robot_kind: 'amr',
        manufacturer_id: manufacturerId,
        multi_load: cols > 1,
        payload_slots: {
          rows: 1,
          cols,
          levels: 1,
          cells: Array.from({ length: cols }, (_, col) => ({ id: `A${col + 1}`, row: 0, col, level: 0 })),
        },
      },
    });
    expect(res.status()).toBe(201);
  }
  const payloadsOf = async (name: string) => {
    const res = await request.get(`/api/v1/robot-models?filter[name]=${encodeURIComponent(name)}`, auth);
    const slots = ((await res.json()) as { items: Array<{ payload_slots: { cells: Array<{ id: string; payload_ids?: string[] }> } }> })
      .items[0].payload_slots;
    return slots.cells.map((c) => [c.id, c.payload_ids ?? []]);
  };
  const open = async (name: string) => {
    await page.getByPlaceholder('모델명으로 검색…').fill(name);
    await rowByName(page, name).click();
    await expect(page.getByRole('heading', { name })).toBeVisible();
  };
  const save = async () => {
    await page.getByTestId('edit-toggle-save').click();
    await expect(page.getByTestId('detail-editing')).toBeHidden();
  };
  const picker = page.getByRole('combobox', { name: '받는 운반물' });
  const accepted = page.getByTestId('robot-accepted-payloads');
  await page.goto('/master/robots');

  // A single-load model shows its one slot's field without the cell grid; empty reads as any payload.
  await open(single);
  await expect(accepted).toHaveText('모든 운반물');
  await page.getByTestId('detail-edit').click();
  await expect(page.getByText('자리 1 — 한 번에 하나만 싣습니다')).toBeVisible();
  await expect(picker).toHaveAttribute('placeholder', '모든 운반물');
  await picker.click();
  await page.getByRole('option', { name: SEED.payload }).click();
  await save();
  expect(await payloadsOf(single)).toEqual([['A1', [payloadId]]]);
  await expect(accepted).toHaveText(SEED.payload);

  // A multi-load slot takes a pick, and one button copies it to every slot.
  await open(multi);
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  await page.getByRole('button', { name: 'A1', exact: true }).click();
  await picker.click();
  await page.getByRole('option', { name: SEED.payload }).click();
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: '모든 자리에 같게' }).click();
  await save();
  expect(await payloadsOf(multi)).toEqual([
    ['A1', [payloadId]],
    ['A2', [payloadId]],
  ]);
  await expect(accepted).toHaveText(SEED.payload);

  // Clearing one slot lets the model take any payload again.
  await page.getByTestId('detail-edit').click();
  await page.getByRole('button', { name: 'A2', exact: true }).click();
  await picker.focus();
  await page.keyboard.press('Backspace');
  await expect(picker).toHaveAttribute('placeholder', '모든 운반물');
  await save();
  expect(await payloadsOf(multi)).toEqual([
    ['A1', [payloadId]],
    ['A2', []],
  ]);
  await expect(accepted).toHaveText('모든 운반물');
});

/**
 * Where a slot sits on the body and the sides its payload passes through (ADR-115): kept through
 * edits of anything else, typed with a minus sign, refused half typed, and folded away on a model
 * with one slot, where they are nearly always left empty.
 */
test('a robot model slot keeps and takes its place on the body and its loading sides', async ({ page, request, cleanup }) => {
  const single = 'e2e-amr-place-one';
  const multi = 'e2e-amr-place-two';
  cleanup.track('robot-models', single);
  cleanup.track('robot-models', multi);
  await cleanup.reclaim();
  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const orgRes = await request.get(`/api/v1/organizations?filter[name]=${encodeURIComponent(SEED.organization)}`, auth);
  const manufacturerId = ((await orgRes.json()) as { items: Array<{ id: string }> }).items[0].id;
  const rear = { body_offset: { x_mm: -700, y_mm: 0, z_mm: 620 }, transfer_mrad: [1_570] };
  for (const [name, cells] of [
    [single, [{ id: 'A1', row: 0, col: 0, level: 0 }]],
    [multi, [{ id: 'A1', row: 0, col: 0, level: 0 }, { id: 'A2', row: 0, col: 1, level: 0, ...rear }]],
  ] as const) {
    const res = await request.post('/api/v1/robot-models', {
      ...auth,
      data: {
        name,
        robot_kind: 'amr',
        manufacturer_id: manufacturerId,
        multi_load: cells.length > 1,
        payload_slots: { rows: 1, cols: cells.length, levels: 1, cells },
      },
    });
    expect(res.status(), await res.text()).toBe(201);
  }
  type Placed = { id: string; body_offset?: object; transfer_mrad?: number[] };
  const cellsOf = async (name: string) => {
    const res = await request.get(`/api/v1/robot-models?filter[name]=${encodeURIComponent(name)}`, auth);
    return ((await res.json()) as { items: Array<{ payload_slots: { cells: Placed[] } }> }).items[0].payload_slots.cells;
  };
  const open = async (name: string) => {
    await page.getByPlaceholder('모델명으로 검색…').fill(name);
    await rowByName(page, name).click();
    await expect(page.getByRole('heading', { name })).toBeVisible();
  };
  const edit = async () => {
    await page.getByTestId('detail-edit').click();
    await expect(page.getByTestId('detail-editing')).toBeVisible();
  };
  const save = async () => {
    await page.getByTestId('edit-toggle-save').click();
    await expect(page.getByTestId('detail-editing')).toBeHidden();
  };
  const axis = (name: 'x' | 'y' | 'z') => page.getByTestId(`slot-place-${name}_mm`);
  const faces = page.getByTestId('slot-faces');
  const side = (name: string) =>
    page.getByRole('group', { name: '운반물이 드나드는 쪽' }).getByRole('button', { name, exact: true });
  await page.goto('/master/robots');

  // An edit of something else leaves them to the digit, though 1,570 mrad reads as 90 degrees.
  await open(multi);
  await edit();
  await page.getByLabel('폭 W (mm)').fill('901');
  await save();
  expect((await cellsOf(multi))[1]).toMatchObject({ id: 'A2', ...rear });

  await edit();
  await page.getByRole('button', { name: 'A1', exact: true }).click();
  await expect(page.getByText('비우면 몸체 중심', { exact: true })).toBeVisible();
  await expect(faces).toHaveAttribute('placeholder', '모델의 이재 쪽 모두');
  await axis('x').pressSequentially('-350');
  await expect(axis('x')).toHaveValue('-350');
  await expect(axis('y')).toHaveValue('0');
  await axis('z').fill('620');

  // A side already in is taken out by its button, never put in twice.
  await side('왼쪽').click();
  await side('오른쪽').click();
  await expect(faces).toHaveValue('90, -90');
  await side('오른쪽').click();
  await expect(faces).toHaveValue('90');
  await faces.fill('90, 90, -');
  await expect(page.getByText(/^-180부터 180까지의 각도를/)).toBeVisible();

  // Half typed, it is neither lost on the way to another slot nor saved as something else.
  await page.getByRole('button', { name: 'A2', exact: true }).click();
  await expect(faces).toHaveValue('90');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByText('A1: 운반물이 드나드는 쪽을 고쳐야 저장할 수 있습니다')).toBeVisible();
  await page.getByRole('button', { name: 'A1', exact: true }).click();
  await expect(faces).toHaveValue('90, 90, -');
  await faces.fill('90, 90');

  // No two slots sit in one place, so picking both leaves only the sides to edit.
  await page.getByRole('button', { name: 'A2', exact: true }).click({ modifiers: ['ControlOrMeta'] });
  await expect(axis('x')).toHaveCount(0);
  await expect(faces).toBeVisible();
  await save();
  expect(await cellsOf(multi)).toMatchObject([
    { id: 'A1', body_offset: { x_mm: -350, y_mm: 0, z_mm: 620 }, transfer_mrad: [1_571] },
    { id: 'A2', ...rear },
  ]);

  // Read, a slot shows what it was given.
  await page.getByRole('button', { name: 'A1', exact: true }).click();
  await expect(page.getByTestId('slot-place-given')).toHaveText([
    /앞 -350 · 왼쪽 0 · 높이 620 mm$/,
    /왼쪽$/,
  ]);

  // The one slot of a single-load model keeps them folded until they are given.
  const fold = page.getByRole('button', { name: '위치와 드나드는 쪽' });
  await open(single);
  await edit();
  await expect(fold).toHaveAttribute('aria-expanded', 'false');
  await expect(faces).toHaveCount(0);
  await fold.click();
  await side('앞').click();
  await save();
  const [one] = await cellsOf(single);
  expect(one.transfer_mrad).toEqual([0]);
  expect(one).not.toHaveProperty('body_offset');
  await edit();
  await expect(fold).toHaveAttribute('aria-expanded', 'true');
  await expect(faces).toHaveValue('0');
});

/**
 * A field that also takes a value outside its list narrows the suggestions as one types, and Enter
 * keeps what was typed rather than the first suggestion that contains it; the arrow keys still pick
 * one. Many suggestions are mixed into the catalog, as a large site has.
 */
test('a typed robot comm narrows its suggestions, and Enter keeps the typed value', async ({ page }) => {
  const many = Array.from({ length: 300 }, (_, i) => `link-${i + 1}`);
  await page.route(/\/robot-catalog$/, async (route) => {
    const response = await route.fetch();
    const catalog = (await response.json()) as { comms: string[] };
    await route.fulfill({ response, json: { ...catalog, comms: [...catalog.comms, ...many] } });
  });
  await page.goto('/master/robots');
  await page.getByPlaceholder('모델명으로 검색…').fill(SEED.robotModel);
  await rowByName(page, SEED.robotModel).getByRole('gridcell', { name: SEED.robotModel }).click();
  await page.getByTestId('detail-edit').click();
  const comm = page.getByTestId('robot-comm').getByRole('combobox');

  await comm.fill('ink-29');
  // link-29 and link-290 to link-299 only.
  await expect(page.getByRole('option')).toHaveCount(11);
  await comm.press('Enter');
  await expect(comm).toHaveValue('ink-29');

  // The first arrow opens the list again, the next one reaches its first suggestion.
  await comm.press('ArrowDown');
  await expect(page.getByRole('option')).toHaveCount(11);
  await comm.press('ArrowDown');
  await comm.press('Enter');
  await expect(comm).toHaveValue('link-29');
});

/**
 * The settings a model sets on its robots, against a route that keeps what is put and its version as
 * the server does.
 */
test('robot model settings - each value is kept after reopening, and what is left alone stays', async ({
  page,
  request,
  cleanup,
}) => {
  const model = 'e2e-model-settings';
  cleanup.track('robot-models', model);
  await cleanup.reclaim();
  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const orgs = await request.get(`/api/v1/organizations?filter[name]=${encodeURIComponent(SEED.organization)}`, auth);
  const manufacturer_id = ((await orgs.json()) as { items: { id: string }[] }).items[0].id;
  const created = await request.post('/api/v1/robot-models', {
    ...auth,
    data: { name: model, robot_kind: 'amr', manufacturer_id, path_deviation_mm: 300, heading_deviation_deg: 30 },
  });
  expect(created.status()).toBe(201);
  const id = ((await created.json()) as { id: string }).id;

  const route = `/api/v1/robot-models/${id}/robot-settings`;
  const stored = async () => ((await (await request.get(route, auth)).json()) as { settings: unknown }).settings;
  const elsewhere = async (settings: unknown) =>
    expect((await request.put(route, { ...auth, data: { settings } })).status()).toBe(200);
  const hidden = {
    battery_temperature: { warning_c: 50, danger_c: 55, emergency_c: 60, low_c: -10 },
    precise_drive: { depart_urad: 100_000 },
  };
  await elsewhere(hidden);

  const cell = (path: string) => page.locator(`[data-robot-setting="${path}"]`);
  const field = (path: string) => page.locator(`[data-robot-setting-field="${path}"]`);
  const save = () => page.getByTestId('edit-toggle-save').click();
  const editing = page.getByTestId('detail-editing');
  const choose = async (label: string, option: string) => {
    await page.getByRole('combobox', { name: label }).click();
    await page.getByRole('option', { name: option, exact: true }).click();
  };
  const open = async () => {
    await page.goto('/master/robots');
    await page.getByPlaceholder('모델명으로 검색…').fill(model);
    await page.getByRole('gridcell', { name: model }).first().click();
    await page.getByTestId('detail-tab-settings').click();
  };
  await open();
  // Not set: whose word it is then, and what that is where the file says nothing.
  await expect(cell('start_warning.standstill_ms')).toContainText('로봇 파일 값 · 기본 10초');
  await expect(cell('docking.position_um')).toContainText('기본 판정 안 함');

  await page.getByTestId('detail-edit').click();
  await field('start_warning.standstill_ms').fill('8');
  await field('start_warning.warning_ms').fill('0');
  await field('docking.position_um').fill('10');
  await save();
  // Seen before it leaves the screen, each under its own field.
  await expect(page.getByText('1부터 30까지의 숫자여야 합니다')).toBeVisible();
  await expect(page.getByText('거리와 각도를 함께 정해야 합니다')).toBeVisible();
  expect(await stored()).toEqual(hidden);

  await field('start_warning.warning_ms').fill('3');
  await field('docking.heading_urad').fill('1');
  await choose('컨택터 점검', '점검함');
  await field('after_charge.every_charges').fill('5');
  // The height left is asked for only where the robot waits for it.
  await expect(field('fork.leave.within_mm')).toHaveCount(0);
  await choose('리프트 출발 시점', '높이에 가까워지면');
  await field('fork.leave.within_mm').fill('50');
  await field('fork.wait_ms').fill('30');
  await field('start_up.first_pose_timeout_ms').fill('300');
  await field('panel.long_press_ms').fill('8');
  await save();
  await expect(editing).toHaveCount(0);
  const saved = {
    ...hidden,
    start_warning: { standstill_ms: 8_000, warning_ms: 3_000 },
    after_charge: { contactor: true, every_charges: 5 },
    docking: { position_um: 10_000, heading_urad: 17_453 },
    fork: { leave: { within_mm: 50 }, wait_ms: 30_000 },
    start_up: { first_pose_timeout_ms: 300_000 },
    panel: { long_press_ms: 8_000 },
  };
  expect(await stored()).toEqual(saved);

  await open();
  const shown = {
    'start_warning.standstill_ms': '8초',
    'start_warning.warning_ms': '3초',
    'after_charge.contactor': '점검함',
    'after_charge.every_charges': '충전 5번마다',
    'docking.position_um': '10 mm',
    'docking.heading_urad': '1°',
    'fork.leave': '높이 50 mm 전',
    'fork.wait_ms': '30초',
    'start_up.first_pose_timeout_ms': '300초',
    'panel.long_press_ms': '8초',
  };
  for (const [path, text] of Object.entries(shown)) await expect(cell(path)).toContainText(text);

  // One emptied goes back to the robot's file; the others stay.
  await page.getByTestId('detail-edit').click();
  await field('panel.long_press_ms').fill('');
  await save();
  await expect(cell('panel.long_press_ms')).toContainText('로봇 파일 값 · 기본 10초');
  const rest = Object.fromEntries(Object.entries(saved).filter(([group]) => group !== 'panel'));
  expect(await stored()).toEqual(rest);

  // The model's own form shares the version: a save of either leaves the other free to save, and a
  // heading deviation under the departure angle set here is refused on its field.
  const heading = page.locator('input[name="heading_deviation_deg"]');
  await page.getByTestId('detail-tab-drive').click();
  await page.getByTestId('detail-edit').click();
  await heading.fill('3');
  await save();
  await expect(page.getByText('헤딩 오차는 6° 이상이어야 합니다 — 이 모델의 출발 허용 각도가 5.7° 입니다', { exact: true })).toBeVisible();
  await heading.fill('20');
  await save();
  await expect(editing).toHaveCount(0);
  await page.getByTestId('detail-tab-settings').click();
  await page.getByTestId('detail-edit').click();
  await field('fork.wait_ms').fill('40');
  await save();
  await expect(cell('fork.wait_ms')).toContainText('40초');
  expect(await stored()).toEqual({ ...rest, fork: { leave: { within_mm: 50 }, wait_ms: 40_000 } });

  // Someone else saves while this one edits: nothing is overwritten, and what they saved is read.
  await page.getByTestId('detail-edit').click();
  await field('panel.long_press_ms').fill('9');
  await elsewhere({ panel: { long_press_ms: 6_000 } });
  await save();
  await expect(editing).toHaveCount(0);
  await expect(cell('panel.long_press_ms')).toContainText('6초');
  expect(await stored()).toEqual({ panel: { long_press_ms: 6_000 } });

  // What only the server can tell is said under the field it names, and what was typed stays. The
  // limits read are widened so that the card lets the value go.
  await page.route(`**${route}`, async (intercepted) => {
    if (intercepted.request().method() !== 'GET') return intercepted.continue();
    const response = await intercepted.fetch();
    const body = (await response.json()) as { limits: { path: string; max: number }[] };
    const limits = body.limits.map((l) => (l.path === 'panel.long_press_ms' ? { ...l, max: 900_000 } : l));
    return intercepted.fulfill({ response, json: { ...body, limits } });
  });
  await open();
  await page.getByTestId('detail-edit').click();
  await field('panel.long_press_ms').fill('600');
  await save();
  await expect(page.getByText('범위 벗어남')).toBeVisible();
  await expect(field('panel.long_press_ms')).toHaveValue('600');
});

test('robot model settings - an alarm is found by name, set only as its grade allows, and a temperature refused by the server is said', async ({
  page,
  request,
  cleanup,
}) => {
  const model = 'e2e-model-alarms';
  cleanup.track('robot-models', model);
  await cleanup.reclaim();
  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const orgs = await request.get(`/api/v1/organizations?filter[name]=${encodeURIComponent(SEED.organization)}`, auth);
  const manufacturer_id = ((await orgs.json()) as { items: { id: string }[] }).items[0].id;
  const created = await request.post('/api/v1/robot-models', { ...auth, data: { name: model, robot_kind: 'amr', manufacturer_id } });
  expect(created.status()).toBe(201);
  const id = ((await created.json()) as { id: string }).id;
  const stored = async () =>
    ((await (await request.get(`/api/v1/robot-models/${id}/robot-settings`, auth)).json()) as { settings: unknown }).settings;
  const shot = async (name: string) => {
    if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${name}.png` });
  };

  const field = (path: string) => page.locator(`[data-robot-setting-field="${path}"]`);
  const save = () => page.getByTestId('edit-toggle-save').click();
  const row = (key: string) => page.locator(`[data-alarm-setting="${key}"]`);
  const dialog = page.getByRole('dialog');
  const ok = page.getByTestId('alarm-setting-ok');
  const of = (name: string) => dialog.locator(`[data-alarm-field="${name}"]`);
  const grade = async (option: RegExp) => {
    await dialog.getByRole('combobox', { name: '등급' }).click();
    await page.getByRole('option', { name: option }).click();
  };

  await page.goto('/master/robots');
  await page.getByPlaceholder('모델명으로 검색…').fill(model);
  await page.getByRole('gridcell', { name: model }).first().click();
  await page.getByTestId('detail-tab-settings').click();
  await expect(page.getByText('따로 정한 알람 없음')).toBeVisible();
  await page.getByTestId('detail-edit').click();

  // One nothing can be set of is in the list with why, and cannot be picked.
  await page.getByTestId('alarm-setting-add').click();
  await expect(ok).toBeDisabled();
  await dialog.getByRole('combobox', { name: '알람' }).fill('브레이크가 고장');
  const brake = page.getByRole('option', { name: /브레이크가 고장을 알렸습니다/ });
  await expect(brake).toContainText('안전 센서와 제동은 로봇에서만 정함');
  await expect(brake).toHaveAttribute('aria-disabled', 'true');

  await dialog.getByRole('combobox', { name: '알람' }).fill('IMU');
  await shot('alarm-pick');
  await page.getByRole('option', { name: /IMU 가 응답하지 않아/ }).click();
  // At the alarm's own grade, a warning, it does not pause: how to stop and when to move on are not asked.
  await expect(of('slow')).toBeVisible();
  await expect(of('resumeHold')).toHaveCount(0);
  await grade(/^위험/);
  await expect(of('resumeHold')).toHaveAttribute('placeholder', '기본 3');
  await of('resumeHold').fill('5');
  await dialog.getByRole('combobox', { name: '멈추는 방식' }).click();
  await page.getByRole('option', { name: '즉시 정지' }).click();
  await of('slow').fill('90');
  await ok.click();
  await expect(dialog.getByText('0.1부터 20까지의 숫자여야 합니다')).toBeVisible();
  await of('slow').fill('');
  await shot('alarm-form');
  await ok.click();
  await expect(dialog).toHaveCount(0);
  await expect(row('IMU_COMM_LOSS')).toContainText('즉시 정지 · 재개 대기 5초');

  // Taken back to a milder grade, what only a pause uses goes with it.
  await row('IMU_COMM_LOSS').getByRole('button', { name: '알람 설정' }).click();
  await grade(/^주의/);
  await ok.click();
  await expect(row('IMU_COMM_LOSS')).not.toContainText('재개 대기');

  // The sixteen steps of an exchange are one line, saved one by one.
  await page.getByTestId('alarm-setting-add').click();
  await dialog.getByRole('combobox', { name: '알람' }).fill('받기 신호');
  await page.getByRole('option', { name: /받기 신호 교환의 단계 시간 초과/ }).click();
  await grade(/^위험/);
  await ok.click();
  await expect(row('PIO_TIMEOUT_RECEIVE')).toBeVisible();

  await field('alarms.resume_hold_ms').fill('4');
  await field('battery_temperature.warning_c').fill('54');
  await save();
  await expect(page.getByText('네 온도를 함께 정해야 합니다')).toHaveCount(3);
  await field('battery_temperature.danger_c').fill('55');
  await field('battery_temperature.emergency_c').fill('60');
  await field('battery_temperature.low_c').fill('-10');
  await save();
  // Danger must be two degrees above the warning, which only the server says.
  await expect(page.getByText('다른 값과 안 맞음').first()).toBeVisible();
  await shot('alarm-edit');
  expect(await stored()).toEqual({});
  await field('battery_temperature.warning_c').fill('50');
  await save();
  await expect(page.getByTestId('detail-editing')).toHaveCount(0);

  const receive = Array.from({ length: 16 }, (_, i) => ({ code: `PIO_TIMEOUT_RECEIVE_${String(i).padStart(2, '0')}`, grade: 'Danger' }));
  const temperatures = { warning_c: 50, danger_c: 55, emergency_c: 60, low_c: -10 };
  expect(await stored()).toEqual({
    alarms: { resume_hold_ms: 4_000, codes: [{ code: 'IMU_COMM_LOSS', grade: 'Caution' }, ...receive] },
    battery_temperature: temperatures,
  });
  await row('PIO_TIMEOUT_RECEIVE').scrollIntoViewIfNeeded();
  await shot('alarm-read');

  await page.getByTestId('detail-edit').click();
  await row('PIO_TIMEOUT_RECEIVE').getByRole('button', { name: '설정 지우기' }).click();
  await save();
  await expect(page.getByTestId('detail-editing')).toHaveCount(0);
  expect(await stored()).toEqual({
    alarms: { resume_hold_ms: 4_000, codes: [{ code: 'IMU_COMM_LOSS', grade: 'Caution' }] },
    battery_temperature: temperatures,
  });
});

test('robot model settings - how the model is built is folded away, its sides are picked on the robot, and what goes wrong there opens it', async ({
  page,
  request,
  cleanup,
}) => {
  const model = 'e2e-model-structure';
  cleanup.track('robot-models', model);
  await cleanup.reclaim();
  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const orgs = await request.get(`/api/v1/organizations?filter[name]=${encodeURIComponent(SEED.organization)}`, auth);
  const manufacturer_id = ((await orgs.json()) as { items: { id: string }[] }).items[0].id;
  const created = await request.post('/api/v1/robot-models', { ...auth, data: { name: model, robot_kind: 'amr', manufacturer_id } });
  expect(created.status()).toBe(201);
  const id = ((await created.json()) as { id: string }).id;
  const stored = async () =>
    ((await (await request.get(`/api/v1/robot-models/${id}/robot-settings`, auth)).json()) as { settings: unknown }).settings;
  const cell = (path: string) => page.locator(`[data-robot-setting="${path}"]`);
  const field = (path: string) => page.locator(`[data-robot-setting-field="${path}"]`);
  const side = (path: string, name: string) =>
    page.locator(`[data-robot-faces="${path}"]`).getByRole('button', { name, exact: true });
  const save = () => page.getByTestId('edit-toggle-save').click();
  const structure = page.getByRole('button', { name: /^모델 구조/ });
  const precise = page.getByRole('button', { name: /^정밀 접근/ });
  const editing = page.getByTestId('detail-editing');

  await page.goto('/master/robots');
  await page.getByPlaceholder('모델명으로 검색…').fill(model);
  await page.getByRole('gridcell', { name: model }).first().click();
  await page.getByTestId('detail-tab-settings').click();
  await expect(structure).toContainText('정한 값 없음');
  await expect(cell('faces.transfer_mrad')).toHaveCount(0);
  await structure.click();
  await expect(cell('faces.transfer_mrad')).toContainText('로봇 파일 값 · 기본 앞');

  await page.getByTestId('detail-edit').click();
  const transfer = field('faces.transfer_mrad');
  await side('faces.transfer_mrad', '왼쪽').click();
  await side('faces.transfer_mrad', '오른쪽').click();
  await side('faces.transfer_mrad', '앞').click();
  await expect(transfer).toHaveValue('90, -90, 0');
  await side('faces.transfer_mrad', '앞').click();
  await expect(transfer).toHaveValue('90, -90');
  await expect(side('faces.transfer_mrad', '왼쪽')).toHaveAttribute('aria-pressed', 'true');
  await expect(side('faces.transfer_mrad', '앞')).toHaveAttribute('aria-pressed', 'false');
  // An angle between two sides is typed; one that is none holds the save.
  await field('faces.charge_mrad').fill('180, 200');
  await field('fork.under_mm').fill('20');
  await save();
  await expect(page.getByText('-180부터 180까지의 각도를 쉼표로 나눠 적어야 합니다')).toBeVisible();
  await field('faces.charge_mrad').fill('180, 30');
  await expect(structure).toContainText('정한 값 3');

  // The final speed over the slow one is for the server to refuse, and opens what was folded over it.
  await precise.click();
  await field('precise_drive.creep_mmps').fill('20');
  await field('precise_drive.settle_mmps').fill('30');
  await precise.click();
  await expect(field('precise_drive.settle_mmps')).toHaveCount(0);
  await save();
  await expect(field('precise_drive.settle_mmps')).toBeInViewport();
  await expect(field('precise_drive.settle_mmps')).toBeFocused();
  await expect(page.getByText('다른 값과 안 맞음').first()).toBeVisible();
  expect(await stored()).toEqual({});
  await field('precise_drive.settle_mmps').fill('10');
  await field('precise_drive.align_urad').fill('1');
  await field('precise_drive.stop_um').fill('1.5');
  await save();
  await expect(editing).toHaveCount(0);

  expect(await stored()).toEqual({
    fork: { under_mm: 20 },
    faces: { transfer_mrad: [1_571, -1_571], charge_mrad: [3_142, 524] },
    precise_drive: { align_urad: 17_453, creep_mmps: 20, settle_mmps: 10, stop_um: 1_500 },
  });
  await expect(cell('faces.transfer_mrad')).toContainText('왼쪽 · 오른쪽');
  await expect(cell('faces.charge_mrad')).toContainText('뒤 · 왼쪽 30°');
  await expect(cell('precise_drive.creep_mmps')).toContainText('20 mm/s');
  await expect(precise).toContainText('정한 값 4');
});

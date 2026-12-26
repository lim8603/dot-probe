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
test('robot model settings - each value is kept after reopening, and what the card does not show stays', async ({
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
  const created = await request.post('/api/v1/robot-models', { ...auth, data: { name: model, robot_kind: 'amr', manufacturer_id } });
  expect(created.status()).toBe(201);
  const id = ((await created.json()) as { id: string }).id;

  let version = 1;
  let settings: Record<string, unknown> = { battery_temperature: { warning_c: 50, danger_c: 55, emergency_c: 60, low_c: -10 } };
  let refuse: unknown[] | null = null;
  const puts: { ifMatch: string | undefined; settings: unknown }[] = [];
  const limits = [
    ['start_warning.standstill_ms', 0, 60_000],
    ['start_warning.warning_ms', 1_000, 30_000],
    ['start_up.first_pose_timeout_ms', 10_000, 3_600_000],
    ['after_charge.every_charges', 1, 1_000],
    ['docking.position_um', 1_000, 100_000],
    ['docking.heading_urad', 1_000, 175_000],
    ['fork.leave.within_mm', 0, 5_000],
    ['fork.wait_ms', 1_000, 600_000],
    ['panel.long_press_ms', 5_000, 60_000],
  ].map(([path, min, max]) => ({ path, min, max }));
  const defaults = {
    start_warning: { standstill_ms: 10_000, warning_ms: 2_000 },
    start_up: { first_pose_timeout_ms: 180_000 },
    after_charge: { contactor: false, every_charges: 1 },
    fork: { leave: 'at_once' },
    panel: { long_press_ms: 10_000 },
  };
  await page.route(`**/api/v1/robot-models/${id}/robot-settings`, async (route) => {
    const req = route.request();
    if (req.method() === 'PUT') {
      const body = req.postDataJSON() as { settings: Record<string, unknown> };
      puts.push({ ifMatch: req.headers()['if-match'], settings: body.settings });
      if (req.headers()['if-match'] !== `"${version}"`) return route.fulfill({ status: 412, json: { error: 'changed' } });
      if (refuse) return route.fulfill({ status: 422, json: { error: 'robot settings refused', refused: refuse } });
      settings = body.settings;
      version += 1;
    }
    return route.fulfill({
      headers: { ETag: `"${version}"` },
      json: { robot_model_id: id, settings, limits, defaults, updated_at: '2026-12-26T00:00:00Z' },
    });
  });

  const cell = (path: string) => page.locator(`[data-robot-setting="${path}"]`);
  const field = (path: string) => page.locator(`[data-robot-setting-field="${path}"]`);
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
  await field('start_warning.standstill_ms').fill('20');
  await field('start_warning.warning_ms').fill('0');
  await field('docking.position_um').fill('10');
  await page.getByTestId('edit-toggle-save').click();
  // Seen before it leaves the screen, each under its own field.
  await expect(page.getByText('1부터 30까지의 숫자여야 합니다')).toBeVisible();
  await expect(page.getByText('거리와 각도를 함께 정해야 합니다')).toBeVisible();
  expect(puts).toEqual([]);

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
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toHaveCount(0);
  const saved = {
    battery_temperature: { warning_c: 50, danger_c: 55, emergency_c: 60, low_c: -10 },
    start_warning: { standstill_ms: 20_000, warning_ms: 3_000 },
    after_charge: { contactor: true, every_charges: 5 },
    docking: { position_um: 10_000, heading_urad: 17_453 },
    fork: { leave: { within_mm: 50 }, wait_ms: 30_000 },
    start_up: { first_pose_timeout_ms: 300_000 },
    panel: { long_press_ms: 8_000 },
  };
  expect(puts).toEqual([{ ifMatch: '"1"', settings: saved }]);

  await open();
  const shown = {
    'start_warning.standstill_ms': '20초',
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
  await page.getByTestId('edit-toggle-save').click();
  await expect(cell('panel.long_press_ms')).toContainText('로봇 파일 값 · 기본 10초');
  const rest = Object.fromEntries(Object.entries(saved).filter(([group]) => group !== 'panel'));
  expect(puts.at(-1)).toEqual({ ifMatch: '"2"', settings: rest });

  // What only the server can tell is said under the field it names, and what was typed stays.
  refuse = [{ path: 'panel.long_press_ms', name: 'panel.long_press_ms', reason: 'conflicts' }];
  await page.getByTestId('detail-edit').click();
  await field('panel.long_press_ms').fill('9');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByText('다른 값과 안 맞음')).toBeVisible();
  await expect(field('panel.long_press_ms')).toHaveValue('9');

  // Someone else saved meanwhile: nothing is overwritten, and what they saved is read.
  refuse = null;
  version = 7;
  settings = { panel: { long_press_ms: 6_000 } };
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toHaveCount(0);
  await expect(cell('panel.long_press_ms')).toContainText('6초');
});

import { expect, test } from './fixtures';
import { apiToken, rowByName } from './helpers';
import { SEED } from './seed-data';

/**
 * Drive limits by load (ADR-099) on a live server: a site-made payload tag, a payload that
 * carries it and pins a number, and a robot model whose override for that payload the card stages
 * and its one save writes. The preview tables are the motion kernel's own answer, so each step
 * reads a number with the source chip that set it.
 */
test('a tag, a payload and a robot model override meet in one preview', async ({ page, request, cleanup }) => {
  const tag = 'e2e-open-tank';
  const payload = 'e2e-drive-tote';
  const model = 'e2e-drive-agv';
  cleanup.track('payloads', payload);
  cleanup.track('payload-tags', tag);
  cleanup.track('robot-models', model);
  await cleanup.reclaim();

  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  // The card's form requires a manufacturer; the seed organization stands in.
  const orgs = await request.get(`/api/v1/organizations?filter[name]=${encodeURIComponent(SEED.organization)}`, auth);
  const manufacturerId = ((await orgs.json()) as { items: { id: string; name: string }[] }).items.find(
    (o) => o.name === SEED.organization,
  )?.id;
  expect(manufacturerId).toBeTruthy();
  const created = await request.post('/api/v1/robot-models', {
    ...auth,
    data: {
      name: model,
      robot_kind: 'amr',
      manufacturer_id: manufacturerId,
      drive_profile: { speed_mps: 1.5, accel_mps2: 0.8, lateral_accel_mps2: 1.0 },
    },
  });
  expect(created.status()).toBe(201);
  const modelId = ((await created.json()) as { id: string }).id;
  expect((await request.post('/api/v1/payloads', { ...auth, data: { name: payload, weight_kg: 20 } })).status()).toBe(201);
  const dialog = page.getByRole('dialog');

  // The tag: a name in the dialog, then the card opens in edit mode for its presets.
  await page.goto('/master/payload-tags');
  await expect(page.getByRole('heading', { name: '주행 프로파일', exact: true })).toBeVisible();
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('주행 프로파일 추가')).toBeVisible();
  await dialog.getByLabel('이름').fill(tag);
  await dialog.getByRole('button', { name: '추가', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  const presets = page.getByTestId('tag-presets');
  await presets.getByLabel('횡가속').fill('0.3');
  await page.getByTestId('drive-band-add').click();
  await page.getByLabel('아래(m/s)').fill('0.3');
  await page.getByLabel('위(m/s)').fill('0.5');
  await page.getByLabel('지날 때 최소 가속(m/s²)').fill('0.4');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  // Read, only the axis said gets a cell; the rest fold into one line.
  await expect(presets.getByText('횡가속')).toBeVisible();
  await expect(presets).toContainText('비움 · 최고 속도');
  await expect(page.getByTestId('drive-bands')).toContainText('0.5');

  // The payload carries the tag and pins its top speed; the preview names both sources.
  await page.goto('/master/payloads');
  await page.getByPlaceholder('이름으로 검색…').fill(payload);
  await page.getByRole('gridcell', { name: payload, exact: true }).click();
  await page.getByTestId('detail-tab-drive').click();
  await page.getByTestId('detail-edit').click();
  await page.getByTestId('payload-tags').getByRole('button', { name: tag }).click();
  await page.getByTestId('payload-pinned').getByLabel('최고 속도').fill('1.0');
  await page.getByRole('combobox', { name: '로봇 모델' }).click();
  await page.getByRole('option', { name: model, exact: true }).click();
  // The preview works on the draft before it is saved.
  const table = page.getByTestId('drive-limits-table');
  await expect(table.locator('[data-axis="speed_mps"]')).toContainText('고정');
  await expect(table.locator('[data-axis="lateral_accel_mps2"]')).toContainText(`프로파일 · ${tag}`);
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await expect(page.getByTestId('payload-tags')).toContainText(tag);
  await expect(table.locator('[data-axis="speed_mps"]')).toContainText('1 m/s');
  await expect(table.locator('[data-axis="accel_mps2"]')).toContainText('설치 후 튜닝');

  // A tag a payload carries cannot be deleted.
  await page.goto('/master/payload-tags');
  await expect(rowByName(page, tag).getByRole('button', { name: '삭제' })).toBeDisabled();

  // The robot model stages an override for the payload; the card's save writes it.
  await page.goto('/master/robots');
  await page.getByPlaceholder('모델명으로 검색…').fill(model);
  await page.getByRole('gridcell', { name: model }).first().click();
  await page.getByTestId('detail-tab-drive').click();
  await expect(page.getByTestId('robot-profile')).toContainText('1.5');
  await page.getByTestId('detail-edit').click();
  await page.getByTestId('robot-override-add').click();
  await page.getByRole('combobox', { name: '운반물' }).click();
  await page.getByRole('option', { name: payload, exact: true }).click();
  await dialog.getByTestId('robot-override-axes').getByLabel('최고 속도').fill('0.6');
  await dialog.getByTestId('robot-override-ok').click();
  await expect(dialog).toBeHidden();
  await expect(page.getByTestId('robot-overrides')).toContainText(payload);
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  const pairs = await request.get(`/api/v1/robot-models/${modelId}/payload-limits`, auth);
  expect(((await pairs.json()) as { drive_limits: { limits: { speed_mps?: number } } }[]).map((p) => p.drive_limits.limits.speed_mps)).toEqual([0.6]);
  await page.getByRole('combobox', { name: '운반물' }).click();
  await page.getByRole('option', { name: payload, exact: true }).click();
  await expect(page.getByTestId('drive-limits-table').locator('[data-axis="speed_mps"]')).toContainText('쌍');
});

/**
 * A robot model's overrides are rows of their own, read beside the model. Until they are read the
 * card offers no edit, and a save compares the draft with the overrides it began from: a slow read
 * neither shows as none nor deletes them.
 */
test('a robot model is edited only once its overrides are read, and a save keeps them', async ({ page, request, cleanup }) => {
  const payload = 'e2e-late-pair-tote';
  const model = 'e2e-late-pair-agv';
  cleanup.track('payloads', payload);
  cleanup.track('robot-models', model);
  await cleanup.reclaim();

  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const orgs = await request.get(`/api/v1/organizations?filter[name]=${encodeURIComponent(SEED.organization)}`, auth);
  const manufacturerId = ((await orgs.json()) as { items: { id: string; name: string }[] }).items.find(
    (o) => o.name === SEED.organization,
  )?.id;
  const created = await request.post('/api/v1/robot-models', {
    ...auth,
    data: { name: model, robot_kind: 'amr', manufacturer_id: manufacturerId, drive_profile: { speed_mps: 1.5 } },
  });
  expect(created.status()).toBe(201);
  const modelId = ((await created.json()) as { id: string }).id;
  const tote = await request.post('/api/v1/payloads', { ...auth, data: { name: payload, weight_kg: 20 } });
  const payloadId = ((await tote.json()) as { id: string }).id;
  const pairPath = `/api/v1/robot-models/${modelId}/payload-limits`;
  expect(
    (await request.put(`${pairPath}/${payloadId}`, { ...auth, data: { drive_limits: { limits: { speed_mps: 0.6 } } } })).status(),
  ).toBe(200);
  const before = await (await request.get(pairPath, auth)).json();

  let release!: () => void;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  let asked!: () => void;
  const askedOnce = new Promise<void>((resolve) => {
    asked = resolve;
  });
  const deletes: string[] = [];
  await page.route(`**/robot-models/${modelId}/payload-limits**`, async (route) => {
    const method = route.request().method();
    if (method === 'GET') {
      asked();
      await held;
    }
    if (method === 'DELETE') deletes.push(route.request().url());
    await route.continue();
  });

  await page.goto('/master/robots');
  await page.getByPlaceholder('모델명으로 검색…').fill(model);
  await page.getByRole('gridcell', { name: model }).first().click();
  await askedOnce;
  // Not read yet: no edit to begin on none.
  await expect(page.getByTestId('detail-edit')).toHaveCount(0);
  release();
  await page.getByTestId('detail-edit').click();
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  expect(deletes).toEqual([]);
  expect(await (await request.get(pairPath, auth)).json()).toEqual(before);
});

test('a robot model keeps, sets and clears the share of the stability limit it drives by', async ({ page, request, cleanup }) => {
  const model = 'e2e-margin-agv';
  cleanup.track('robot-models', model);
  await cleanup.reclaim();
  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const orgs = await request.get(`/api/v1/organizations?filter[name]=${encodeURIComponent(SEED.organization)}`, auth);
  const manufacturerId = ((await orgs.json()) as { items: { id: string; name: string }[] }).items.find(
    (o) => o.name === SEED.organization,
  )?.id;
  const created = await request.post('/api/v1/robot-models', {
    ...auth,
    data: {
      name: model,
      robot_kind: 'amr',
      manufacturer_id: manufacturerId,
      drive_profile: { speed_mps: 1.5 },
      body_mass_kg: 120,
      support_width_mm: 500,
      deck_height_mm: 400,
      body_cog_height_mm: 200,
      stability_margin: 0.4,
      // The one slot the card writes for a model that carries one payload.
      payload_slots: { rows: 1, cols: 1, levels: 1, cells: [{ id: 'A1', row: 0, col: 0, level: 0, enabled: true }] },
    },
  });
  expect(created.status(), await created.text()).toBe(201);
  const { id } = (await created.json()) as { id: string };
  const stored = async (): Promise<Record<string, unknown>> => {
    const row = (await (await request.get(`/api/v1/robot-models/${id}`, auth)).json()) as Record<string, unknown>;
    return { ...row, updated_at: undefined };
  };
  const before = await stored();

  await page.goto('/master/robots');
  await page.getByPlaceholder('모델명으로 검색…').fill(model);
  await page.getByRole('gridcell', { name: model }).first().click();
  await page.getByTestId('detail-tab-drive').click();
  const tab = page.getByTestId('robot-drive-tab');
  const share = tab.getByLabel('안정 한계 사용 비율');
  const save = async () => {
    await page.getByTestId('edit-toggle-save').click();
    await expect(page.getByTestId('detail-editing')).toBeHidden();
  };

  // Another field changed: the share, and all else, stays.
  await page.getByTestId('detail-edit').click();
  await expect(share).toHaveValue('0.4');
  await tab.getByLabel('차체 중량 (kg)').fill('130');
  await save();
  expect(await stored()).toEqual({ ...before, body_mass_kg: 130 });

  await page.getByTestId('detail-edit').click();
  await share.fill('1.5');
  await page.getByTestId('edit-toggle-save').click();
  await expect(tab.getByText('0보다 크고 1 이하인 수를 입력하세요')).toBeVisible();
  await share.fill('0.3');
  await save();
  expect(await stored()).toEqual({ ...before, body_mass_kg: 130, stability_margin: 0.3 });

  await page.getByTestId('detail-edit').click();
  await share.fill('');
  await save();
  await expect(tab.getByText('기본 0.5', { exact: true })).toBeVisible();
  expect(await stored()).toEqual({ ...before, body_mass_kg: 130, stability_margin: null });
});

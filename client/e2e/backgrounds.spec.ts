import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { apiToken, rowByName } from './helpers';
import { expect, test } from './fixtures';

/**
 * Background (map) live-server e2e (the `MapMasterDetail` mockup). Assumptions and helpers:
 * ./helpers.ts; cleanup: ./fixtures.ts.
 *
 * First spec: add a blank background → background with an empty v1 (frame) → version table
 * (current, publisher, source "blank", no description column) → edit (name, background
 * description) → API binding → delete.
 * Second spec: add from a file (DXF) → size locked to the analysed value → next → wizard
 * layer mapping → CRS → publish → v1 source "import" → publish v2 through the API → restore
 * (confirm only) → v3 source "restored from v1" with `restored_from` → tiles are served.
 * Third spec: a PNG skips the mapping step and publishes with a scale, then the raster
 * editor recalibrates it into v2.
 *
 * Data sources: `/maps`, `/map-imports`, `/maps/{id}/versions[/blank|/vector|/{v}/restore]`.
 */

test('add background: blank v1, version table, edit description, value binding, delete', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-bg';
  const renamed = `${name}-renamed`;
  cleanup.track('maps', name);
  cleanup.track('maps', renamed);
  // Fixed names, so first remove rows a crashed previous run left behind.
  await cleanup.reclaim();
  await page.goto('/master/backgrounds');
  await expect(page.getByRole('heading', { name: '배경 도면', exact: true })).toBeVisible();

  // The "PDF not yet supported" notice lives in the page-guide drawer, not the page body, so it is not checked here.

  const dialog = page.getByRole('dialog');

  // Add = one file field; with no file the background is blank, and name and size are required.
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('배경 추가')).toBeVisible();
  await expect(dialog.getByRole('radio')).toHaveCount(0);
  // Add stays disabled until name and size are filled.
  await expect(dialog.getByRole('button', { name: '추가' })).toBeDisabled();

  await dialog.getByRole('textbox', { name: '이름', exact: true }).fill(name);
  await dialog.getByLabel('배경 설명').fill('e2e 빈 현장');
  await dialog.getByLabel('폭 (m)').fill('24');
  await dialog.getByLabel('높이 (m)').fill('12');
  await dialog.getByRole('button', { name: '추가' }).click();
  await expect(page.getByText('빈 배경이 v1 로 만들어졌습니다.')).toBeVisible({ timeout: 30_000 });
  await expect(dialog).toBeHidden();

  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await expect(rowByName(page, name)).toBeVisible();

  // Select → version table: v1 current, publisher, source "blank", no description column.
  await rowByName(page, name).getByRole('gridcell', { name, exact: true }).click();
  // Referencing-solutions tab: no solution pins it yet. The editor opens a blank background (frame only) too.
  await page.getByTestId('detail-tab-references').click();
  await expect(page.getByTestId('background-references')).toContainText('참조하는 솔루션이 없습니다');
  await page.getByTestId('detail-tab-compose').click();
  await expect(page.getByTestId('background-open-editor')).toBeEnabled();
  // Site extent = the blank frame, 24 × 12.
  await expect(page.getByText('폭 24.0 m × 높이 12.0 m')).toBeVisible();
  await page.getByTestId('detail-tab-versions').click();
  const versions = page.getByRole('table', { name: '발행 배경 버전' });
  await expect(versions.getByRole('columnheader', { name: '발행자' })).toBeVisible();
  await expect(versions.getByRole('columnheader', { name: '출처' })).toBeVisible();
  await expect(versions.getByRole('columnheader', { name: '설명' })).toHaveCount(0);
  await expect(versions.getByText('v1', { exact: true })).toBeVisible();
  await expect(versions.getByText('현재')).toBeVisible();
  await expect(versions.getByText('빈 배경')).toBeVisible();
  await expect(versions.getByText('admin')).toBeVisible();
  // The latest row has no restore button.
  await expect(versions.getByRole('button', { name: '되돌리기' })).toHaveCount(0);
  await expect(page.getByRole('heading', { name: '월드팩 계보', exact: true })).toHaveCount(0);
  await page.getByTestId('detail-tab-compose').click();

  // Edit name and background description; there is no source-type field (publishing fills it).
  // Editing happens inside the card, so the row has no edit icon.
  await expect(rowByName(page, name).getByRole('button', { name: '편집' })).toHaveCount(0);
  await page.getByTestId('detail-edit').click();
  await expect(page.getByTestId('detail-editing')).toBeVisible();
  await expect(page.getByLabel('소스 종류')).toHaveCount(0);
  await page.getByRole('textbox', { name: '이름', exact: true }).fill(renamed);
  await page.getByRole('textbox', { name: '배경 설명' }).fill('e2e 빈 현장 · 이름 변경');
  await page.getByTestId('edit-toggle-save').click();
  await expect(page.getByTestId('detail-editing')).toBeHidden();
  await page.getByPlaceholder('이름으로 검색…').fill(renamed);
  await expect(rowByName(page, renamed)).toBeVisible();

  // API check: the description belongs to the background; a version has a source but no description.
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const res = await request.get(`/api/v1/maps?filter[name]=${encodeURIComponent(renamed)}`, auth);
  const body = (await res.json()) as {
    items: Array<{ id: string; name: string; description: string | null; cad_source_type: string | null }>;
  };
  expect(body.items.length).toBe(1);
  expect(body.items[0]).toMatchObject({ name: renamed, description: 'e2e 빈 현장 · 이름 변경', cad_source_type: 'probe-vec' });
  const versionList = (await (
    await request.get(`/api/v1/maps/${body.items[0].id}/versions`, auth)
  ).json()) as { items: Array<Record<string, unknown>> };
  expect(versionList.items.length).toBe(1);
  expect(versionList.items[0]).toMatchObject({ version_no: 1, source_filename: 'blank.probe-vec', restored_from: null });
  expect(versionList.items[0]).not.toHaveProperty('description');

  // Cleanup: delete.
  await rowByName(page, renamed).getByRole('button', { name: '삭제' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '삭제' }).click();
  await expect(rowByName(page, renamed)).toHaveCount(0);
});

test('add background: DXF file, wizard mapping, CRS, publish, restore (confirm only)', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-import';
  // Import creates a background version and tile assets; force delete also reclaims the files on disk.
  cleanup.track('maps', name);
  // Fixed name, so first remove a row a crashed previous run left behind.
  await cleanup.reclaim();
  const fixture = fileURLToPath(new URL('fixtures/site-plan.dxf', import.meta.url));

  await page.goto('/master/backgrounds');
  const dialog = page.getByRole('dialog');

  // Add from a file: name → pick the file → size from analysis, locked → next.
  await page.getByRole('button', { name: '추가' }).click();
  await expect(dialog.getByText('배경 추가')).toBeVisible();
  await dialog.getByRole('textbox', { name: '이름', exact: true }).fill(name);
  await dialog.getByTestId('background-file-input').setInputFiles(fixture);
  await expect(dialog.getByText('site-plan.dxf')).toBeVisible();
  await expect(dialog.getByText('레이어 2개', { exact: false })).toBeVisible();
  // Reads $INSUNITS=4 (mm) as 10 m × 6 m; analysed and locked (the same width and height fields as a blank background).
  await expect(dialog.getByLabel('폭 (m)')).toHaveValue('10.0');
  await expect(dialog.getByLabel('높이 (m)')).toHaveValue('6.0');
  await expect(dialog.getByLabel('폭 (m)')).toBeDisabled();
  await expect(dialog.getByText('분석값 · 잠김')).toBeVisible();
  await dialog.getByRole('button', { name: '다음' }).click();

  // The wizard is a full screen that replaces the page and opens at layer mapping, with no upload step.
  const wizard = page.getByTestId('background-import');
  await expect(wizard.getByRole('heading', { name: '배경 임포트', exact: true })).toBeVisible();
  await expect(wizard.getByTestId('background-import-target')).toHaveText(`${name} → v1`);
  await expect(wizard.getByText('파일 업로드')).toHaveCount(0);
  const wallsRow = wizard.getByRole('row').filter({ hasText: 'WALLS' });
  await expect(wallsRow).toBeVisible();
  await expect(wizard.getByRole('img', { name: '도면 미리보기' })).toBeVisible();
  // Unmapped layers default to drawing and are never silently promoted to walls. See ADR-028.
  await expect(wizard.getByText('벽·구조물 0', { exact: false })).toBeVisible();
  await wallsRow.getByRole('combobox').click();
  await page.getByRole('option', { name: '벽·구조물' }).click();
  await expect(wizard.getByText('벽·구조물 1', { exact: false })).toBeVisible();
  await wizard.getByRole('button', { name: '다음' }).click();

  // CRS: scale prefilled → 10 m × 6 m site extent → publish.
  await expect(wizard.getByText('폭 10.0 m × 높이 6.0 m')).toBeVisible();
  await wizard.getByRole('button', { name: '임포트 시작' }).click();
  await expect(wizard.getByText('배경 버전이 생성되었습니다')).toBeVisible({ timeout: 30_000 });
  await expect(wizard.getByText(/@[0-9a-f]{6}/)).toHaveCount(0);
  // The header strip and the footer both have a close button with the same name; use the footer's.
  await wizard.getByRole('button', { name: '닫기' }).last().click();
  await expect(wizard).toBeHidden();

  // Version table: v1 source "import · DXF".
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await rowByName(page, name).getByRole('gridcell', { name, exact: true }).click();
  await page.getByTestId('detail-tab-versions').click();
  const versions = page.getByRole('table', { name: '발행 배경 버전' });
  await expect(versions.getByText('v1', { exact: true })).toBeVisible();
  await expect(versions.getByText('임포트 · DXF')).toBeVisible();

  // Add v2 (editor publish) through the API, then restore v1 on screen.
  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const maps = (await (
    await request.get(`/api/v1/maps?filter[name]=${encodeURIComponent(name)}`, auth)
  ).json()) as { items: Array<{ id: string; cad_source_type: string }> };
  expect(maps.items.length).toBe(1);
  expect(maps.items[0].cad_source_type).toBe('DXF');
  const mapId = maps.items[0].id;
  const job = await request.post(`/api/v1/maps/${mapId}/versions/vector`, {
    ...auth,
    data: {
      source: {
        layers: [{ name: 'frame', semantic: 'drawing' }],
        segments: [
          { layer: 0, x1: 0, y1: 0, x2: 8, y2: 0 },
          { layer: 0, x1: 8, y1: 0, x2: 8, y2: 5 },
        ],
      },
      crs: { unit_scale: 1, origin_x: 0, origin_y: 0, y_axis_down: false },
    },
  });
  expect(job.status()).toBe(202);
  // The screen re-reads once the publish job finishes and v2 exists.
  await expect
    .poll(
      async () => {
        const list = (await (await request.get(`/api/v1/maps/${mapId}/versions`, auth)).json()) as {
          items: Array<{ version_no: number }>;
        };
        return list.items.length;
      },
      { timeout: 30_000 },
    )
    .toBe(2);
  await page.reload();
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await rowByName(page, name).getByRole('gridcell', { name, exact: true }).click();
  await page.getByTestId('detail-tab-versions').click();
  await expect(versions.getByText('v2', { exact: true })).toBeVisible();
  await expect(versions.getByText('편집기')).toBeVisible();

  // Restore on the v1 row → confirm only (no input field) → v3 with source "restored from v1".
  const v1Row = versions.getByRole('row').filter({ hasText: '임포트 · DXF' });
  await v1Row.getByRole('button', { name: '되돌리기' }).click();
  await expect(dialog.getByText('v1 로 되돌리기')).toBeVisible();
  await expect(dialog.getByText('되돌리면 v3 이 됩니다', { exact: false })).toBeVisible();
  await expect(dialog.getByRole('textbox')).toHaveCount(0);
  await dialog.getByRole('button', { name: '되돌리기' }).click();
  await expect(page.getByText('v1 을 v3 으로 복원했습니다.')).toBeVisible();
  await expect(versions.getByText('v3', { exact: true })).toBeVisible();
  await expect(versions.getByText('v1 에서 복원')).toBeVisible();

  const list = (await (await request.get(`/api/v1/maps/${mapId}/versions?sort=version_no:desc`, auth)).json()) as {
    items: Array<{ id: string; version_no: number; restored_from: number | null; tile_count: number; created_by_name: string }>;
  };
  expect(list.items.map((v) => [v.version_no, v.restored_from])).toEqual([
    [3, 1],
    [2, null],
    [1, null],
  ]);
  expect(list.items[0].created_by_name).toBe('admin');

  // Tiles are actually served (z0 = the whole site in one tile).
  const v1 = list.items[2];
  expect(v1.tile_count).toBeGreaterThan(0);
  const tile = await request.get(`/api/v1/maps/${mapId}/versions/${v1.id}/tiles/0/0/0`, auth);
  expect(tile.ok()).toBeTruthy();
  expect(tile.headers()['content-type']).toBe('image/png');

  // Cleanup.
  await request.delete(`/api/v1/maps/${mapId}`, auth);
});

test('add background: PNG skips the mapping step and publishes with a scale', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-raster';
  cleanup.track('maps', name);
  // Fixed name, so first remove a row a crashed previous run left behind.
  await cleanup.reclaim();
  const fixture = fileURLToPath(new URL('fixtures/site-plan.png', import.meta.url));

  await page.goto('/master/backgrounds');
  const dialog = page.getByRole('dialog');

  await page.getByRole('button', { name: '추가' }).click();
  await dialog.getByRole('textbox', { name: '이름', exact: true }).fill(name);
  await dialog.getByTestId('background-file-input').setInputFiles(fixture);
  await expect(dialog.getByText('site-plan.png')).toBeVisible();
  // A raster has no layers to classify, which removes the mapping step.
  await expect(dialog.getByText('레이어 0개', { exact: false })).toBeVisible();
  // An image has no unit, so the size locks in pixels (drawing units).
  await expect(dialog.getByLabel('폭 (도면 단위)')).toHaveValue('400.0');
  await expect(dialog.getByLabel('높이 (도면 단위)')).toHaveValue('200.0');
  // Taking the file out with its X turns the dialog back to a blank background, and picking it again returns.
  await dialog.getByRole('button', { name: '파일 빼기' }).click();
  await expect(dialog.getByText('site-plan.png')).toHaveCount(0);
  await expect(dialog.getByLabel('폭 (m)')).toBeEnabled();
  await expect(dialog.getByRole('button', { name: '추가', exact: true })).toBeVisible();
  await dialog.getByTestId('background-file-input').setInputFiles(fixture);
  await expect(dialog.getByLabel('폭 (도면 단위)')).toHaveValue('400.0');
  await dialog.getByRole('button', { name: '다음' }).click();

  // The wizard goes straight to the CRS; the stepper has no mapping step at all.
  const wizard = page.getByTestId('background-import');
  await expect(wizard.getByRole('heading', { name: '배경 임포트', exact: true })).toBeVisible();
  await expect(wizard.getByText('레이어 매핑')).toBeHidden();
  await expect(wizard.getByText('이미지 배경은 레이어가 없어', { exact: false })).toBeVisible();

  // A 400 × 200 px image at 5 cm/px gives 20 m × 10 m. Images open with a manual scale.
  await expect(wizard.getByRole('combobox', { name: '단위 스케일' })).toContainText('직접 입력');
  await wizard.getByLabel('도면 1단위 (m)').fill('0.05');
  await expect(wizard.getByText('폭 20.0 m × 높이 10.0 m')).toBeVisible();
  await wizard.getByRole('button', { name: '임포트 시작' }).click();

  await expect(wizard.getByText('배경 버전이 생성되었습니다')).toBeVisible({ timeout: 30_000 });
  await expect(wizard.getByText(/@[0-9a-f]{6}/)).toHaveCount(0);
  await wizard.getByRole('button', { name: '닫기' }).last().click();
  await expect(wizard).toBeHidden();

  const token = await apiToken(request);
  const auth = { headers: { Authorization: `Bearer ${token}` } };
  const maps = (await (
    await request.get(`/api/v1/maps?filter[name]=${encodeURIComponent(name)}`, auth)
  ).json()) as { items: Array<{ id: string; cad_source_type: string }> };
  expect(maps.items.length).toBe(1);
  expect(maps.items[0].cad_source_type).toBe('PNG');

  const versions = (await (
    await request.get(`/api/v1/maps/${maps.items[0].id}/versions`, auth)
  ).json()) as { items: Array<{ id: string; layer_mapping: unknown[]; tile_count: number; source_format: string }> };
  expect(versions.items[0].layer_mapping).toEqual([]);
  expect(versions.items[0].tile_count).toBeGreaterThan(0);

  // A raster source opens for calibration only: the one tool is calibrate, the picture's frame
  // is the document, and saving republishes the same picture with the new calibration.
  // Moving the origin by 2 m and saving puts v2 in place, still a PNG.
  expect(versions.items[0].source_format).toBe('PNG');
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await rowByName(page, name).getByRole('gridcell', { name, exact: true }).click();
  await page.getByTestId('background-open-editor').click();
  const editor = page.getByTestId('background-editor');
  await expect(page).toHaveURL(new RegExp(`/master/backgrounds/${maps.items[0].id}/editor$`));
  await expect(editor.getByTestId('background-editor-raster')).toHaveText('보정만');
  await expect(editor.getByTestId('background-tool-calibrate')).toHaveAttribute('aria-pressed', 'true');
  await expect(editor.getByTestId('background-tool-select')).toHaveCount(0);
  await expect(editor.getByTestId('background-tool-snap')).toHaveCount(0);
  await expect(editor.getByTestId('background-editor-raster-note')).toBeVisible();
  await expect(editor.getByTestId('calibrate-unit')).toContainText('0.05 m');
  const originX = editor.getByTestId('calibrate-origin-x');
  await originX.fill('2');
  await originX.press('Enter');
  await editor.getByTestId('background-editor-save').click();
  const saveDialog = page.getByRole('dialog');
  await expect(saveDialog.getByTestId('background-save-outcome')).toHaveText('저장하면 v2 이 됩니다 — 저장 후에는 고칠 수 없습니다');
  await expect(saveDialog.getByTestId('background-change-origin')).toContainText('(0, 0) → (2, 0) m');
  await saveDialog.getByTestId('background-save-confirm').click();
  await expect(page.getByText('v2 으로 저장했습니다')).toBeVisible({ timeout: 30_000 });
  await expect(page).toHaveURL(/\/master\/backgrounds$/);

  const republished = (await (
    await request.get(`/api/v1/maps/${maps.items[0].id}/versions?sort=version_no:desc`, auth)
  ).json()) as { items: Array<{ version_no: number; source_format: string; crs: { origin_x: number; unit_scale: number }; extent: { min_x: number }; tile_count: number }> };
  expect(republished.items[0].version_no).toBe(2);
  expect(republished.items[0].source_format).toBe('PNG');
  expect(republished.items[0].crs.origin_x).toBe(2);
  expect(republished.items[0].crs.unit_scale).toBe(0.05);
  expect(republished.items[0].extent.min_x).toBeCloseTo(2, 6);
  expect(republished.items[0].tile_count).toBeGreaterThan(0);

  await request.delete(`/api/v1/maps/${maps.items[0].id}`, auth);
});

/**
 * An analysis answer belongs to the file it was asked for. A file taken out and replaced while its
 * analysis was still under way must not lend that late answer to the next file: "Next" waits for the
 * answer of the file now picked, and the size and name shown are that file's.
 */
test('add background: a late analysis of a file taken out is not used for the next file', async ({ page }) => {
  const png = readFileSync(fileURLToPath(new URL('fixtures/site-plan.png', import.meta.url)));
  const dxf = readFileSync(fileURLToPath(new URL('fixtures/site-plan.dxf', import.meta.url)));
  const releases = new Map<string, () => void>();
  await page.route('**/api/v1/map-imports', async (route) => {
    const body = route.request().postDataBuffer()?.toString('latin1') ?? '';
    const held = ['b-plan.dxf', 'c-plan.png'].find((name) => body.includes(`filename="${name}"`));
    if (!held) return route.continue();
    const response = await route.fetch();
    await new Promise<void>((release) => releases.set(held, release));
    await route.fulfill({ response });
  });
  // Resolves once the browser has the held answer, so what follows is checked after it landed.
  const release = async (name: string) => {
    await expect.poll(() => releases.has(name)).toBe(true);
    const landed = page.waitForResponse(
      (r) =>
        r.url().endsWith('/map-imports') &&
        (r.request().postDataBuffer()?.toString('latin1') ?? '').includes(`filename="${name}"`),
    );
    releases.get(name)?.();
    await landed;
  };

  await page.goto('/master/backgrounds');
  const dialog = page.getByRole('dialog');
  await page.getByRole('button', { name: '추가' }).click();
  await dialog.getByRole('textbox', { name: '이름', exact: true }).fill('e2e-late-analysis');
  const input = dialog.getByTestId('background-file-input');
  const next = dialog.getByRole('button', { name: '다음' });

  // A is analysed; B is picked and its analysis held; B is taken out while A's answer still shows.
  await input.setInputFiles({ name: 'a-plan.png', mimeType: 'image/png', buffer: png });
  await expect(dialog.getByText('a-plan.png')).toBeVisible();
  await input.setInputFiles({ name: 'b-plan.dxf', mimeType: 'application/dxf', buffer: dxf });
  await expect.poll(() => releases.has('b-plan.dxf')).toBe(true);
  await dialog.getByRole('button', { name: '파일 빼기' }).click();

  // C is picked and held too; B's late answer lands first and must not stand for C.
  await input.setInputFiles({ name: 'c-plan.png', mimeType: 'image/png', buffer: png });
  await release('b-plan.dxf');
  await expect(dialog.getByText('b-plan.dxf')).toHaveCount(0);
  await expect(next).toBeDisabled();

  await release('c-plan.png');
  await expect(dialog.getByText('c-plan.png')).toBeVisible();
  await expect(dialog.getByLabel('폭 (도면 단위)')).toHaveValue('400.0');
  await expect(next).toBeEnabled();
  await dialog.getByRole('button', { name: '취소' }).click();
});

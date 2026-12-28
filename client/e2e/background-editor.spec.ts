/**
 * Background editor E2E. See ADR-064.
 *
 * First spec (calibration): seed DXF v1 -> "Open editor" on background detail -> the page
 * is replaced by the editor -> three calibrations (typed theta, two-point scale, picked
 * origin) -> undo -> close confirmation -> "Save" publishes v2 -> back on the same row's
 * Versions tab -> **CRS checked over the API** -> reopen from v2.
 * Second spec (vector editing): select a segment -> edit endpoint and layer -> draw a
 * segment (grid snap) -> add, rename, classify, hide and delete layers -> Delete and undo ->
 * save -> **document checked over the API** -> a version row's "Edit" starts from that version.
 * Third spec (end to end): **drag** an endpoint (grid snap) -> save v2 -> the solution stays
 * pinned to v1 -> "Update background" (repin) -> the layout editor's tiles come from **v2**.
 *
 * Data sources: `/maps/{id}/versions/{v}/source` and `/maps/{id}/versions/vector`.
 */
import type { Page } from '@playwright/test';
import { apiToken, rowByName } from './helpers';
import { expect, test } from './fixtures';
import { publishBackgroundVersion } from './background';

interface BackgroundTestHook {
  map: { getPixelFromCoordinate(coordinate: number[]): number[] | null };
  drawing: { getFeatures(): unknown[] };
}

/** Number of segments actually drawn on the canvas; hidden layers are not drawn. */
async function drawnCount(page: Page): Promise<number> {
  return page.evaluate(
    () => (window as unknown as { __probeBackgroundTest?: BackgroundTestHook }).__probeBackgroundTest?.drawing.getFeatures().length ?? -1,
  );
}

/** Page coordinates of a site point in metres; OL pixels are viewport-relative, so the offset is added. */
async function siteToScreen(page: Page, site: [number, number]): Promise<[number, number]> {
  const viewport = page.getByTestId('background-canvas').locator('.ol-viewport').first();
  const box = (await viewport.boundingBox())!;
  const pixel = await page.evaluate(
    ([x, y]) =>
      (window as unknown as { __probeBackgroundTest?: BackgroundTestHook }).__probeBackgroundTest?.map.getPixelFromCoordinate([x, y]) ?? null,
    site,
  );
  expect(pixel, 'canvas test hook missing (not running under vite dev?)').not.toBeNull();
  return [box.x + pixel![0], box.y + pixel![1]];
}

/** The whole drawing must be inside the canvas right after opening; without the fit it is clipped off screen. */
async function expectDrawingFitted(page: Page, corners: [number, number][]): Promise<void> {
  await page.waitForTimeout(450);
  const box = (await page.getByTestId('background-canvas').boundingBox())!;
  for (const corner of corners) {
    const [x, y] = await siteToScreen(page, corner);
    expect(x, `x of ${corner.join(',')}`).toBeGreaterThan(box.x);
    expect(x, `x of ${corner.join(',')}`).toBeLessThan(box.x + box.width);
    expect(y, `y of ${corner.join(',')}`).toBeGreaterThan(box.y);
    expect(y, `y of ${corner.join(',')}`).toBeLessThan(box.y + box.height);
  }
}

/** Same formula as the editor (unit -> rotation -> origin, y up): where a drawing corner sits on site now. */
function siteOf(crs: { unit: number; deg: number; ox: number; oy: number }, x: number, y: number): [number, number] {
  const theta = (crs.deg * Math.PI) / 180;
  const sx = x * crs.unit;
  const sy = y * crs.unit;
  return [sx * Math.cos(theta) - sy * Math.sin(theta) + crs.ox, sx * Math.sin(theta) + sy * Math.cos(theta) + crs.oy];
}

/** How the screen prints numbers: up to three decimals with trailing zeros dropped. */
function shown(value: number): string {
  const text = value.toFixed(3).replace(/\.?0+$/, '');
  return text === '-0' ? '0' : text;
}

/** A calibration change refits the canvas to the drawing (200 ms); click with coordinates taken after that. */
async function clickSite(page: Page, site: [number, number]): Promise<void> {
  await page.waitForTimeout(450);
  const [x, y] = await siteToScreen(page, site);
  await page.mouse.click(x, y);
  // Keep consecutive clicks from being merged into a double click by the browser.
  await page.waitForTimeout(350);
}

test('background editor - three calibrations + undo + close confirmation + save = v2 + reopen', async ({ page, request, cleanup }) => {
  const name = 'e2e-bg-editor';
  cleanup.track('maps', name);
  await cleanup.reclaim();

  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const mapRes = await request.post('/api/v1/maps', { ...auth, data: { name } });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const mapId = ((await mapRes.json()) as { id: string }).id;
  // A 10 000 x 6 000 mm hall; unit 0.001 makes it 10 x 6 m on site.
  await publishBackgroundVersion(request, auth, mapId);

  await page.goto('/master/backgrounds');
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await rowByName(page, name).getByRole('gridcell', { name, exact: true }).click();
  // Detail header = "Open editor" and "New version from file" (import only).
  await expect(page.getByRole('button', { name: '파일에서 새 버전' })).toBeVisible();
  await page.getByTestId('background-open-editor').click();

  // ── The page is replaced by the editor; the only button is "Save", locked while nothing changed ──
  await expect(page).toHaveURL(new RegExp(`/master/backgrounds/${mapId}/editor$`));
  const editor = page.getByTestId('background-editor');
  await expect(editor.getByTestId('background-editor-from')).toHaveText('v1 에서 출발');
  const save = editor.getByTestId('background-editor-save');
  await expect(save).toBeDisabled();
  // The editor opens on the select tool; calibration is picked from the tool column, which turns on the overlay.
  await expect(editor.getByTestId('background-tool-select')).toHaveAttribute('aria-pressed', 'true');
  await expect(editor.getByTestId('background-editor-ghost')).toHaveAttribute('aria-pressed', 'false');
  await editor.getByTestId('background-tool-calibrate').click();
  await expect(editor.getByTestId('background-editor-ghost')).toHaveAttribute('aria-pressed', 'true');
  await expect(editor.getByTestId('calibrate-unit')).toContainText('0.001 m');

  // ── Rotation = typed theta; undoing it leaves nothing unsaved ──────────────
  const theta = editor.getByTestId('calibrate-rotation');
  await theta.fill('-1.4');
  await theta.press('Enter');
  await expect(save).toBeEnabled();
  await expect(editor.getByTestId('background-ghost-tag')).toHaveText('v1 겹쳐 보기');
  await editor.getByRole('button', { name: '되돌리기' }).click();
  await expect(theta).toHaveValue('0');
  await expect(save).toBeDisabled();
  await editor.getByRole('button', { name: '다시 실행' }).click();
  await expect(theta).toHaveValue('-1.4');

  // The status bar follows the pointer.
  const [hoverX, hoverY] = await siteToScreen(page, [5, 5]);
  await page.mouse.move(hoverX, hoverY);
  await expect(editor.getByText(/x: -?[\d.]+, y: -?[\d.]+ \(m\)/)).toBeVisible();

  // ── Scale = pick two points and type the measured length: a 10 m edge becomes 20 m ──
  await editor.getByTestId('calibrate-pick-scale').click();
  await expect(editor.getByTestId('background-editor-hint')).toHaveText('실측 거리를 아는 두 점 중 첫 점을 클릭하세요');
  // Picks snap to drawing endpoints (10 px); pick the two corners of the hall's bottom edge.
  const rotated = { unit: 0.001, deg: -1.4, ox: 0, oy: 0 };
  await clickSite(page, siteOf(rotated, 0, 0));
  await expect(editor.getByTestId('background-editor-hint')).toHaveText('둘째 점을 클릭하세요');
  await clickSite(page, siteOf(rotated, 10000, 0));
  await expect(editor.getByTestId('calibrate-span')).toBeVisible();
  const measured = editor.getByTestId('calibrate-measured');
  await expect(measured).toHaveValue('10');
  await measured.fill('20');
  await measured.press('Enter');
  await expect(editor.getByTestId('calibrate-unit')).toContainText('0.002 m');
  // The picked points stick to the drawing: after rescaling they are the same two points and the distance is now the measured one.
  await expect(measured).toHaveValue('20');

  // ── Origin = picked on the map: the picked spot becomes (0, 0) ─────────────
  await editor.getByTestId('calibrate-pick-origin').click();
  await expect(editor.getByTestId('background-editor-hint')).toHaveText('좌표 원점(0, 0)이 될 자리를 클릭하세요');
  // Use the hall's opposite corner as origin; the first point (0, 0) stayed put when the scale changed.
  const corner = siteOf({ ...rotated, unit: 0.002 }, 10000, 6000);
  await clickSite(page, corner);
  await expect(editor.getByTestId('calibrate-origin-x')).toHaveValue(shown(-corner[0]));
  await expect(editor.getByTestId('calibrate-origin-y')).toHaveValue(shown(-corner[1]));

  // ── Close = confirm when unsaved; cancel keeps everything ──────────────────
  await editor.getByTestId('background-editor-close').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('저장하지 않은 변경이 있습니다 — 닫으면 사라집니다')).toBeVisible();
  await expect(dialog.getByTestId('background-close-lost')).toHaveText('3건이 사라집니다');
  await dialog.getByRole('button', { name: '취소' }).click();
  await expect(dialog).toBeHidden();

  // The browser's Back asks the same; cancelling keeps every change and the editor.
  await page.goBack();
  await expect(dialog.getByTestId('background-close-lost')).toHaveText('3건이 사라집니다');
  await dialog.getByRole('button', { name: '취소' }).click();
  await expect(dialog).toBeHidden();
  await expect(page).toHaveURL(new RegExp(`/master/backgrounds/${mapId}/editor$`));
  await expect(theta).toHaveValue('-1.4');

  // ── Save = one v2 publish, no description field, three changes ────────────
  await save.click();
  await expect(dialog.getByTestId('background-save-outcome')).toHaveText('저장하면 v2 이 됩니다 — 저장 후에는 고칠 수 없습니다');
  await expect(dialog.getByRole('textbox')).toHaveCount(0);
  await expect(dialog.getByTestId('background-change-origin')).toContainText(`(0, 0) → (${shown(-corner[0])}, ${shown(-corner[1])}) m`);
  await expect(dialog.getByTestId('background-change-scale')).toContainText('0.001 → 0.002 m');
  await expect(dialog.getByTestId('background-change-rotation')).toContainText('0° → -1.4°');
  await dialog.getByTestId('background-save-confirm').click();
  await expect(page.getByText('v2 으로 저장했습니다')).toBeVisible({ timeout: 30_000 });

  // ── Back on the same row's Versions tab: v2 current, source "editor" ─────
  await expect(page).toHaveURL(/\/master\/backgrounds$/);
  const versions = page.getByRole('table', { name: '발행 배경 버전' });
  await expect(versions.locator('[data-version-row="2"]')).toContainText('편집기');
  await expect(versions.locator('[data-version-row="2"]')).toContainText('현재');

  const listed = (await (
    await request.get(`/api/v1/maps/${mapId}/versions?sort=version_no:desc`, auth)
  ).json()) as { items: Array<{ version_no: number; source_format: string; crs: Record<string, number | boolean> }> };
  expect(listed.items.map((v) => v.version_no)).toEqual([2, 1]);
  expect(listed.items[0].source_format).toBe('probe-vec');
  expect(listed.items[0].crs.unit_scale).toBeCloseTo(0.002, 9);
  expect(listed.items[0].crs.origin_x).toBeCloseTo(-corner[0], 9);
  expect(listed.items[0].crs.origin_y).toBeCloseTo(-corner[1], 9);
  expect(listed.items[0].crs.rotation_deg).toBeCloseTo(-1.4, 9);
  expect(listed.items[0].crs.y_axis_down).toBe(false);

  // ── Reopening starts from v2; with nothing changed it closes without confirmation ──
  await page.getByTestId('background-open-editor').click();
  await expect(editor.getByTestId('background-editor-from')).toHaveText('v2 에서 출발');
  await editor.getByTestId('background-tool-calibrate').click();
  await expect(editor.getByTestId('calibrate-rotation')).toHaveValue('-1.4');
  await expect(editor.getByTestId('calibrate-unit')).toContainText('0.002 m');
  await editor.getByTestId('background-editor-close').click();
  await expect(page).toHaveURL(/\/master\/backgrounds$/);
  await expect(page.getByTestId('background-open-editor')).toBeVisible();
});

test('background editor - segment select, endpoint and layer + draw (snap) + layer panel + delete and undo + save + version row "Edit"', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-bg-vector';
  cleanup.track('maps', name);
  await cleanup.reclaim();

  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const mapRes = await request.post('/api/v1/maps', { ...auth, data: { name } });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const mapId = ((await mapRes.json()) as { id: string }).id;
  // Four WALLS segments (a 10 x 6 m hall) plus one A-DOOR; the helper publishes both as
  // "drawing". Layer order in the server document = A-DOOR (L0), WALLS (L1).
  await publishBackgroundVersion(request, auth, mapId);

  await page.goto(`/master/backgrounds/${mapId}/editor`);
  const editor = page.getByTestId('background-editor');
  const save = editor.getByTestId('background-editor-save');
  await expect(editor.getByTestId('background-editor-hint')).toHaveText('선분을 클릭해 고르고, 끝점을 끌어 옮깁니다 · Delete 삭제');
  await expect(editor.getByText('고른 선분이 없습니다')).toBeVisible();
  expect(await drawnCount(page)).toBe(5);
  await expectDrawingFitted(page, [[0, 0], [10, 6]]);

  // ── Select = right wall (10, 0) -> (10, 6): fields read in site metres ────
  await clickSite(page, [10, 3]);
  await expect(editor.getByTestId('segment-start-x')).toHaveValue('10');
  await expect(editor.getByTestId('segment-start-y')).toHaveValue('0');
  await expect(editor.getByTestId('segment-end-y')).toHaveValue('6');
  await expect(editor.getByTestId('segment-length')).toContainText('6 m');

  // Edit the endpoint numerically and move the segment to another layer.
  const endY = editor.getByTestId('segment-end-y');
  await endY.fill('5');
  await endY.press('Enter');
  await expect(editor.getByTestId('segment-length')).toContainText('5 m');
  await expect(save).toBeEnabled();
  await editor.getByTestId('segment-layer').click();
  await page.getByRole('option', { name: 'A-DOOR' }).click();

  // ── Segment tool = two points; a point not on an endpoint snaps to the 0.1 m grid ──
  await editor.getByTestId('background-tool-segment').click();
  await expect(editor.getByTestId('background-editor-hint')).toHaveText('두 점을 클릭해 선분을 그립니다 · Esc 취소');
  await expect(editor.getByTestId('segment-snap')).toContainText('격자 0.1 m · 끝점');
  await editor.getByTestId('segment-draw-layer').click();
  await page.getByRole('option', { name: 'WALLS' }).click();
  await clickSite(page, [1.02, 0.98]);
  await clickSite(page, [4.03, 1.01]);
  expect(await drawnCount(page)).toBe(6);

  // ── Layers = the real layers as is: count, line pattern, name, class, hide, add, delete ──
  await editor.getByTestId('background-tool-layer').click();
  await expect(editor.getByTestId('layer-row-L1')).toContainText('4개 · 긴 파선');
  await expect(editor.getByTestId('layer-row-L0')).toContainText('2개 · 긴 파선');
  await editor.getByTestId('layer-hide-L1').click();
  expect(await drawnCount(page)).toBe(2);
  await editor.getByTestId('layer-hide-L1').click();
  expect(await drawnCount(page)).toBe(6);

  await editor.getByTestId('layer-add').click();
  const added = editor.locator('[data-testid^="layer-name-layer-"]');
  await expect(added).toHaveValue('레이어 1');
  // Server rule: layer names are unique; a clash is not applied and shows the reason.
  await added.fill('WALLS');
  await added.press('Enter');
  await expect(editor.getByText('같은 이름의 레이어가 있습니다')).toBeVisible();
  await added.fill('NOTES');
  await added.press('Enter');
  await editor.locator('[data-testid^="layer-semantic-layer-"]').click();
  await page.getByRole('option', { name: '제외' }).click();
  await expect(editor.locator('[data-testid^="layer-row-layer-"]')).toContainText('0개 · 점선');

  // Deleting a layer takes its segments along (the door and the right wall moved onto it).
  await editor.getByTestId('layer-delete-L0').click();
  await expect(editor.getByTestId('layer-row-L0')).toHaveCount(0);
  expect(await drawnCount(page)).toBe(4);

  // ── Delete = remove the selected segment; undo brings it back ───────────────
  await editor.getByTestId('background-tool-select').click();
  await clickSite(page, [2.5, 1]);
  await expect(editor.getByTestId('segment-start-x')).toHaveValue('1');
  await expect(editor.getByTestId('segment-start-y')).toHaveValue('1');
  await expect(editor.getByTestId('segment-end-x')).toHaveValue('4');
  await page.keyboard.press('Delete');
  expect(await drawnCount(page)).toBe(3);
  await editor.getByRole('button', { name: '되돌리기' }).click();
  expect(await drawnCount(page)).toBe(4);

  // ── Save = one line per kind of change ────────────────────────────────────
  await save.click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByTestId('background-change-segmentsAdded')).toContainText('선분 1개');
  await expect(dialog.getByTestId('background-change-segmentsRemoved')).toContainText('선분 2개');
  await expect(dialog.getByTestId('background-change-layersAdded')).toContainText('레이어 1개');
  await expect(dialog.getByTestId('background-change-layersRemoved')).toContainText('레이어 1개');
  // A segment moved onto a deleted layer counts only as removed; no "moved" or "relayered" line.
  await expect(dialog.getByTestId('background-change-segmentsMoved')).toHaveCount(0);
  await expect(dialog.getByTestId('background-change-segmentsRelayered')).toHaveCount(0);
  await dialog.getByTestId('background-save-confirm').click();
  await expect(page.getByText('v2 으로 저장했습니다')).toBeVisible({ timeout: 30_000 });

  // ── API: the document is stored as edited ─────────────────────────────────
  const listed = (await (
    await request.get(`/api/v1/maps/${mapId}/versions?sort=version_no:desc`, auth)
  ).json()) as { items: Array<{ id: string; version_no: number }> };
  expect(listed.items.map((v) => v.version_no)).toEqual([2, 1]);
  const stored = (await (
    await request.get(`/api/v1/maps/${mapId}/versions/${listed.items[0].id}/source`, auth)
  ).json()) as { source: { layers: Array<{ name: string; semantic: string }>; segments: Array<Record<string, number>> } };
  expect(stored.source.layers).toEqual([
    { name: 'WALLS', semantic: 'drawing' },
    { name: 'NOTES', semantic: 'excluded' },
  ]);
  expect(stored.source.segments).toHaveLength(4);
  const drawn = stored.source.segments[3];
  expect(drawn.layer).toBe(0);
  expect(drawn.x1).toBeCloseTo(1000, 6);
  expect(drawn.y1).toBeCloseTo(1000, 6);
  expect(drawn.x2).toBeCloseTo(4000, 6);
  expect(drawn.y2).toBeCloseTo(1000, 6);

  // ── A version row's "Edit" starts from that version ────────────────────────
  const versions = page.getByRole('table', { name: '발행 배경 버전' });
  await versions.locator('[data-version-row="1"]').getByRole('button', { name: '편집' }).click();
  await expect(page).toHaveURL(new RegExp(`/master/backgrounds/${mapId}/editor\\?from=${listed.items[1].id}$`));
  await expect(editor.getByTestId('background-editor-from')).toHaveText('v1 에서 출발');
  expect(await drawnCount(page)).toBe(5);
  // Saving then yields **latest + 1**, not v1 + 1.
  await editor.getByTestId('background-tool-calibrate').click();
  const theta = editor.getByTestId('calibrate-rotation');
  await theta.fill('2');
  await theta.press('Enter');
  await save.click();
  await expect(dialog.getByTestId('background-save-outcome')).toHaveText('저장하면 v3 이 됩니다 — 저장 후에는 고칠 수 없습니다');
});

test('background editor -> repin - drag an endpoint + save v2, the solution keeps its pin, after repin the layout editor tiles come from v2', async ({
  page,
  request,
  cleanup,
}) => {
  const name = 'e2e-bg-repin';
  const solutionName = 'e2e-bg-repin-sol';
  cleanup.track('solutions', solutionName);
  cleanup.track('maps', name);
  await cleanup.reclaim();

  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const mapRes = await request.post('/api/v1/maps', { ...auth, data: { name } });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const mapId = ((await mapRes.json()) as { id: string }).id;
  const v1 = await publishBackgroundVersion(request, auth, mapId);
  // A solution pins the latest version at creation (v1).
  const solRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: { name: solutionName, map_id: mapId, environment_profile: 'SIMULATION' },
  });
  expect(solRes.ok(), `solution seed (${solRes.status()})`).toBeTruthy();
  const solution = (await solRes.json()) as { id: string; map_version_id: string };
  expect(solution.map_version_id).toBe(v1);

  // ── Drag = top end of the left wall (0, 6) -> (0.5, 5): no endpoint or edge nearby, so it snaps to the 0.1 m grid ──
  await page.goto(`/master/backgrounds/${mapId}/editor`);
  const editor = page.getByTestId('background-editor');
  await expect(editor.getByTestId('background-editor-from')).toHaveText('v1 에서 출발');
  await clickSite(page, [0, 3]);
  await expect(editor.getByTestId('segment-length')).toContainText('6 m');
  await page.waitForTimeout(450);
  const grip = await siteToScreen(page, [0, 6]);
  const drop = await siteToScreen(page, [0.52, 5.03]);
  await page.mouse.move(grip[0], grip[1]);
  await page.mouse.down();
  await page.mouse.move((grip[0] + drop[0]) / 2, (grip[1] + drop[1]) / 2, { steps: 6 });
  await page.mouse.move(drop[0], drop[1], { steps: 6 });
  await page.mouse.up();
  // The drawing decides which end is the start: the moved end is (0.5, 5) and the other stays at (0, 0).
  const ends = async () =>
    [
      `${await editor.getByTestId('segment-start-x').inputValue()},${await editor.getByTestId('segment-start-y').inputValue()}`,
      `${await editor.getByTestId('segment-end-x').inputValue()},${await editor.getByTestId('segment-end-y').inputValue()}`,
    ].sort();
  await expect.poll(ends).toEqual(['0,0', '0.5,5']);

  await editor.getByTestId('background-editor-save').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByTestId('background-change-segmentsMoved')).toContainText('선분 1개');
  await dialog.getByTestId('background-save-confirm').click();
  await expect(page.getByText('v2 으로 저장했습니다')).toBeVisible({ timeout: 30_000 });

  const listed = (await (
    await request.get(`/api/v1/maps/${mapId}/versions?sort=version_no:desc`, auth)
  ).json()) as { items: Array<{ id: string; version_no: number; content_hash: string }> };
  const v2 = listed.items[0].id;
  const v2Hash = listed.items[0].content_hash.slice(0, 8);
  expect(listed.items.map((v) => v.version_no)).toEqual([2, 1]);

  // ── No silent propagation: a new version leaves the solution pinned to v1 ──
  const pinned = async () =>
    ((await (await request.get(`/api/v1/solutions/${solution.id}`, auth)).json()) as { map_version_id: string }).map_version_id;
  expect(await pinned()).toBe(v1);

  // ── "Update background" = explicit repin (confirmed with "Change background") ──
  await page.goto(`/solutions/${solution.id}`);
  await page.getByRole('button', { name: '더 보기', exact: true }).click();
  await page.getByRole('menuitem', { name: '배경 업데이트' }).click();
  await expect(dialog.getByText('배경 업데이트', { exact: true })).toBeVisible();
  await dialog.getByRole('combobox').click();
  // Version option = "v{n} · date (latest)"; no hash.
  await page.getByRole('option', { name: /^v2 · \d{4}-\d{2}-\d{2} \(최신\)$/ }).click();
  // The selected version shows publisher and source; v2 was published by the editor.
  await expect(dialog.getByTestId('repin-selected')).toContainText('· 편집기');
  await dialog.getByRole('button', { name: '배경 바꾸기', exact: true }).click();
  await expect(page.getByText('배경 버전을 바꿨습니다')).toBeVisible();
  expect(await pinned()).toBe(v2);

  // ── The layout editor's floor tiles come from v2 ────────────────────────────
  const tiles: string[] = [];
  page.on('request', (req) => {
    if (req.url().includes(`/maps/${mapId}/versions/`) && req.url().includes('/tiles/')) tiles.push(req.url());
  });
  await page.goto(`/solutions/${solution.id}/layout`);
  await expect.poll(() => tiles.some((url) => url.includes(`/versions/${v2}/tiles/`)), { timeout: 20_000 }).toBe(true);
  expect(tiles.filter((url) => url.includes(`/versions/${v1}/tiles/`))).toEqual([]);

  // The header names the pinned version; its tooltip carries that version's content hash.
  const pinLabel = page.getByTestId('background-pin');
  await expect(pinLabel).toContainText('v2');
  await pinLabel.hover();
  await expect(page.getByRole('tooltip')).toContainText(`@${v2Hash}`);
});

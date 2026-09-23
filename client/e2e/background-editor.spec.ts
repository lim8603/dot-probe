/**
 * 배경 편집기 E2E (TASK-175 S1 · S2 · ADR-064).
 *
 * 첫 스펙(보정): DXF v1 시드 → 배경 상세 「편집기 열기」 → 페이지가 편집기로 교체 → 보정 셋
 * (θ 직접 입력 · 두 점 스케일 · 원점 집기) → 되돌리기 → 닫기 확인 → 「저장」 = v2 발행 →
 * 같은 행 · 「버전」 탭으로 복귀 → **API 로 CRS 반영 확인** → v2 에서 다시 열기.
 * 둘째 스펙(벡터 편집): 선분 선택 → 끝점 · 레이어 고치기 → 선분 그리기(격자 스냅) → 레이어
 * 추가 · 이름 · 분류 · 숨김 · 삭제 → Delete · 되돌리기 → 저장 → **API 로 문서 대조** →
 * 버전 행 「편집」이 그 버전에서 출발한다.
 * 셋째 스펙(S3 · 끝에서 끝): 끝점 **끌기**(격자 스냅) → 저장 v2 → 솔루션은 v1 에 핀된 채 움직이지 않는다 →
 * 「배경 업데이트」(재핀) → 레이아웃 편집기의 타일이 **v2** 에서 온다(ADR-064 · 0045 버전 핀).
 *
 * 데이터소스 = `/maps/{id}/versions/{v}/source` · `/maps/{id}/versions/vector`.
 */
import type { Page } from '@playwright/test';
import { apiToken, rowByName } from './helpers';
import { expect, test } from './fixtures';
import { publishBackgroundVersion } from './background';

interface BackgroundTestHook {
  map: { getPixelFromCoordinate(coordinate: number[]): number[] | null };
  drawing: { getFeatures(): unknown[] };
}

/** 캔버스에 실제로 얹힌 선분 수 — 숨긴 레이어는 그려지지 않는다. */
async function drawnCount(page: Page): Promise<number> {
  return page.evaluate(
    () => (window as unknown as { __probeBackgroundTest?: BackgroundTestHook }).__probeBackgroundTest?.drawing.getFeatures().length ?? -1,
  );
}

/** 현장 m 의 화면(page) 좌표 — OL 픽셀은 뷰포트 기준이라 offset 을 더한다. */
async function siteToScreen(page: Page, site: [number, number]): Promise<[number, number]> {
  const viewport = page.getByTestId('background-canvas').locator('.ol-viewport').first();
  const box = (await viewport.boundingBox())!;
  const pixel = await page.evaluate(
    ([x, y]) =>
      (window as unknown as { __probeBackgroundTest?: BackgroundTestHook }).__probeBackgroundTest?.map.getPixelFromCoordinate([x, y]) ?? null,
    site,
  );
  expect(pixel, '캔버스 테스트 훅이 없다 (vite dev 가 아닌가?)').not.toBeNull();
  return [box.x + pixel![0], box.y + pixel![1]];
}

/** 열자마자 도면 전체가 캔버스 안에 있어야 한다 — 맞춤이 빠지면 도면이 화면 밖으로 잘린다(#205 스크린샷이 잡음). */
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

/** 편집기와 같은 식(단위 → 회전 → 원점 · y축 위) — 도면의 모서리가 지금 현장 어디에 있는지 안다. */
function siteOf(crs: { unit: number; deg: number; ox: number; oy: number }, x: number, y: number): [number, number] {
  const theta = (crs.deg * Math.PI) / 180;
  const sx = x * crs.unit;
  const sy = y * crs.unit;
  return [sx * Math.cos(theta) - sy * Math.sin(theta) + crs.ox, sx * Math.sin(theta) + sy * Math.cos(theta) + crs.oy];
}

/** 화면이 수를 적는 법 — 소수 셋째 자리까지, 꼬리 0 은 걷는다. */
function shown(value: number): string {
  const text = value.toFixed(3).replace(/\.?0+$/, '');
  return text === '-0' ? '0' : text;
}

/** 보정이 바뀌면 캔버스가 도면에 다시 맞춘다(200 ms) — 그 뒤의 좌표로 찍어야 한다. */
async function clickSite(page: Page, site: [number, number]): Promise<void> {
  await page.waitForTimeout(450);
  const [x, y] = await siteToScreen(page, site);
  await page.mouse.click(x, y);
  // 연속 클릭을 브라우저가 더블클릭으로 합치지 않게(layout-editor.spec 실측).
  await page.waitForTimeout(350);
}

test('배경 편집기 — 보정 셋 + 되돌리기 + 닫기 확인 + 저장 = v2 + 다시 열기', async ({ page, request, cleanup }) => {
  const name = 'e2e-bg-editor';
  cleanup.track('maps', name);
  await cleanup.reclaim();

  const auth = { headers: { Authorization: `Bearer ${await apiToken(request)}` } };
  const mapRes = await request.post('/api/v1/maps', { ...auth, data: { name } });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const mapId = ((await mapRes.json()) as { id: string }).id;
  // 10 000 × 6 000 mm 홀 — 단위 0.001 이라 현장 10 × 6 m.
  await publishBackgroundVersion(request, auth, mapId);

  await page.goto('/master/backgrounds');
  await page.getByPlaceholder('이름으로 검색…').fill(name);
  await rowByName(page, name).getByRole('gridcell', { name, exact: true }).click();
  // 상세 머리 = 「편집기 열기」 · 「파일로 새 버전」(임포트 전용 — 디자인 D-B3).
  await expect(page.getByRole('button', { name: '파일로 새 버전' })).toBeVisible();
  await page.getByTestId('background-open-editor').click();

  // ── 페이지가 편집기로 교체된다 — 버튼은 「저장」 하나, 고친 것이 없으면 잠겨 있다 ──
  await expect(page).toHaveURL(new RegExp(`/master/backgrounds/${mapId}/editor$`));
  const editor = page.getByTestId('background-editor');
  await expect(editor.getByTestId('background-editor-from')).toHaveText('v1 에서 출발');
  const save = editor.getByTestId('background-editor-save');
  await expect(save).toBeDisabled();
  // 열면 「선택」 도구다 — 보정은 도구 열에서 고르고, 그 순간 겹쳐 보기가 켜진다(디자인 B 답).
  await expect(editor.getByTestId('background-tool-select')).toHaveAttribute('aria-pressed', 'true');
  await expect(editor.getByTestId('background-editor-ghost')).toHaveAttribute('aria-pressed', 'false');
  await editor.getByTestId('background-tool-calibrate').click();
  await expect(editor.getByTestId('background-editor-ghost')).toHaveAttribute('aria-pressed', 'true');
  await expect(editor.getByTestId('calibrate-unit')).toContainText('0.001 m');

  // ── 회전 = θ 직접 입력 · 되돌리면 미저장이 아니다 ─────────────────────────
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

  // ── 스케일 = 두 점 집고 실측을 적는다: 10 m 로 보이던 변이 20 m 가 된다 ──────
  await editor.getByTestId('calibrate-pick-scale').click();
  await expect(editor.getByTestId('background-editor-hint')).toHaveText('실측 거리를 아는 두 점 중 첫 점을 클릭하세요');
  // 집기는 도면 끝점에 붙는다(10 px) — 홀의 아랫변 두 모서리를 집는다.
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
  // 집은 점은 도면에 붙어 있다 — 배율이 바뀐 뒤에도 같은 두 점이고 거리는 이제 실측이다.
  await expect(measured).toHaveValue('20');

  // ── 원점 = 맵에서 집기: 집은 자리가 (0, 0) 이 된다 ───────────────────────
  await editor.getByTestId('calibrate-pick-origin').click();
  await expect(editor.getByTestId('background-editor-hint')).toHaveText('현장 원점(0, 0)이 될 자리를 클릭하세요');
  // 홀의 맞은편 모서리를 원점으로 — 첫 점(0, 0)은 배율을 고칠 때 제자리에 남았다.
  const corner = siteOf({ ...rotated, unit: 0.002 }, 10000, 6000);
  await clickSite(page, corner);
  await expect(editor.getByTestId('calibrate-origin-x')).toHaveValue(shown(-corner[0]));
  await expect(editor.getByTestId('calibrate-origin-y')).toHaveValue(shown(-corner[1]));

  // ── 닫기 = 미저장이면 확인 · 취소하면 그대로 ─────────────────────────────
  await editor.getByTestId('background-editor-close').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('저장하지 않은 변경이 있습니다 — 닫으면 사라집니다')).toBeVisible();
  await expect(dialog.getByTestId('background-close-lost')).toHaveText('3건이 사라집니다');
  await dialog.getByRole('button', { name: '취소' }).click();
  await expect(dialog).toBeHidden();

  // ── 저장 = v2 발행 하나 · 설명 칸 없음 · 변경 셋 ─────────────────────────
  await save.click();
  await expect(dialog.getByTestId('background-save-outcome')).toHaveText('저장하면 v2 이 됩니다 — 저장 후에는 고칠 수 없습니다');
  await expect(dialog.getByRole('textbox')).toHaveCount(0);
  await expect(dialog.getByTestId('background-change-origin')).toContainText(`(0, 0) → (${shown(-corner[0])}, ${shown(-corner[1])}) m`);
  await expect(dialog.getByTestId('background-change-scale')).toContainText('0.001 → 0.002 m');
  await expect(dialog.getByTestId('background-change-rotation')).toContainText('0° → -1.4°');
  await dialog.getByTestId('background-save-confirm').click();
  await expect(page.getByText('v2 으로 저장했습니다')).toBeVisible({ timeout: 30_000 });

  // ── 같은 행 · 「버전」 탭으로 돌아온다: v2 현재 · 출처 「편집기」 ─────────────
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

  // ── 다시 열면 v2 에서 출발한다 · 고친 것이 없으면 확인 없이 닫힌다 ──────────
  await page.getByTestId('background-open-editor').click();
  await expect(editor.getByTestId('background-editor-from')).toHaveText('v2 에서 출발');
  await editor.getByTestId('background-tool-calibrate').click();
  await expect(editor.getByTestId('calibrate-rotation')).toHaveValue('-1.4');
  await expect(editor.getByTestId('calibrate-unit')).toContainText('0.002 m');
  await editor.getByTestId('background-editor-close').click();
  await expect(page).toHaveURL(/\/master\/backgrounds$/);
  await expect(page.getByTestId('background-open-editor')).toBeVisible();
});

test('배경 편집기 — 선분 선택 · 끝점 · 레이어 + 그리기(스냅) + 레이어 패널 + 삭제 · 되돌리기 + 저장 + 버전 행 「편집」', async ({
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
  // WALLS 넷(10 × 6 m 홀) + A-DOOR 하나 — 헬퍼는 둘 다 「도면」으로 발행한다. 서버 문서의 레이어 순서 = A-DOOR(L0) · WALLS(L1).
  await publishBackgroundVersion(request, auth, mapId);

  await page.goto(`/master/backgrounds/${mapId}/editor`);
  const editor = page.getByTestId('background-editor');
  const save = editor.getByTestId('background-editor-save');
  await expect(editor.getByTestId('background-editor-hint')).toHaveText('선분을 클릭해 고르고, 끝점을 끌어 옮깁니다 · Delete 삭제');
  await expect(editor.getByText('고른 선분이 없습니다')).toBeVisible();
  expect(await drawnCount(page)).toBe(5);
  await expectDrawingFitted(page, [[0, 0], [10, 6]]);

  // ── 선택 = 오른쪽 벽 (10, 0) → (10, 6): 칸은 현장 m 로 읽힌다 ─────────────────
  await clickSite(page, [10, 3]);
  await expect(editor.getByTestId('segment-start-x')).toHaveValue('10');
  await expect(editor.getByTestId('segment-start-y')).toHaveValue('0');
  await expect(editor.getByTestId('segment-end-y')).toHaveValue('6');
  await expect(editor.getByTestId('segment-length')).toContainText('6 m');

  // 끝점을 수로 고친다 · 레이어를 옮긴다.
  const endY = editor.getByTestId('segment-end-y');
  await endY.fill('5');
  await endY.press('Enter');
  await expect(editor.getByTestId('segment-length')).toContainText('5 m');
  await expect(save).toBeEnabled();
  await editor.getByTestId('segment-layer').click();
  await page.getByRole('option', { name: 'A-DOOR' }).click();

  // ── 선분 도구 = 두 점 · 끝점에 붙지 않은 점은 격자 0.1 m 에 맞는다 ─────────────
  await editor.getByTestId('background-tool-segment').click();
  await expect(editor.getByTestId('background-editor-hint')).toHaveText('두 점을 클릭해 선분을 그립니다 · Esc 취소');
  await expect(editor.getByTestId('segment-snap')).toContainText('격자 0.1 m · 끝점');
  await editor.getByTestId('segment-draw-layer').click();
  await page.getByRole('option', { name: 'WALLS' }).click();
  await clickSite(page, [1.02, 0.98]);
  await clickSite(page, [4.03, 1.01]);
  expect(await drawnCount(page)).toBe(6);

  // ── 레이어 = 실제 레이어 그대로 · 개수 · 선 패턴 이름 · 분류 · 숨김 · 추가 · 삭제 ──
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
  // 서버 규칙 = 이름 중복 금지 — 어긋나면 반영하지 않고 사유를 단다.
  await added.fill('WALLS');
  await added.press('Enter');
  await expect(editor.getByText('같은 이름의 레이어가 있습니다')).toBeVisible();
  await added.fill('NOTES');
  await added.press('Enter');
  await editor.locator('[data-testid^="layer-semantic-layer-"]').click();
  await page.getByRole('option', { name: '제외' }).click();
  await expect(editor.locator('[data-testid^="layer-row-layer-"]')).toContainText('0개 · 점선');

  // 레이어를 지우면 그 위의 선분(문 + 옮겨 둔 오른쪽 벽)이 함께 간다.
  await editor.getByTestId('layer-delete-L0').click();
  await expect(editor.getByTestId('layer-row-L0')).toHaveCount(0);
  expect(await drawnCount(page)).toBe(4);

  // ── Delete = 고른 선분 삭제 · 되돌리기 = 되살린다 ────────────────────────────
  await editor.getByTestId('background-tool-select').click();
  await clickSite(page, [2.5, 1]);
  await expect(editor.getByTestId('segment-start-x')).toHaveValue('1');
  await expect(editor.getByTestId('segment-start-y')).toHaveValue('1');
  await expect(editor.getByTestId('segment-end-x')).toHaveValue('4');
  await page.keyboard.press('Delete');
  expect(await drawnCount(page)).toBe(3);
  await editor.getByRole('button', { name: '되돌리기' }).click();
  expect(await drawnCount(page)).toBe(4);

  // ── 저장 = 종류마다 한 줄 ────────────────────────────────────────────────────
  await save.click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByTestId('background-change-segmentsAdded')).toContainText('선분 1개');
  await expect(dialog.getByTestId('background-change-segmentsRemoved')).toContainText('선분 2개');
  await expect(dialog.getByTestId('background-change-layersAdded')).toContainText('레이어 1개');
  await expect(dialog.getByTestId('background-change-layersRemoved')).toContainText('레이어 1개');
  // 지운 레이어로 옮겼던 선분은 「삭제」로만 센다 — 「이동」 · 「레이어」 줄은 서지 않는다.
  await expect(dialog.getByTestId('background-change-segmentsMoved')).toHaveCount(0);
  await expect(dialog.getByTestId('background-change-segmentsRelayered')).toHaveCount(0);
  await dialog.getByTestId('background-save-confirm').click();
  await expect(page.getByText('v2 으로 저장했습니다')).toBeVisible({ timeout: 30_000 });

  // ── API: 문서가 그대로 섰다 ──────────────────────────────────────────────────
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

  // ── 버전 행 「편집」 = 그 버전에서 출발한다(디자인 6차 g) ──────────────────────
  const versions = page.getByRole('table', { name: '발행 배경 버전' });
  await versions.locator('[data-version-row="1"]').getByRole('button', { name: '편집' }).click();
  await expect(page).toHaveURL(new RegExp(`/master/backgrounds/${mapId}/editor\\?from=${listed.items[1].id}$`));
  await expect(editor.getByTestId('background-editor-from')).toHaveText('v1 에서 출발');
  expect(await drawnCount(page)).toBe(5);
  // 저장하면 v1 다음이 아니라 **최신 다음**이 된다.
  await editor.getByTestId('background-tool-calibrate').click();
  const theta = editor.getByTestId('calibrate-rotation');
  await theta.fill('2');
  await theta.press('Enter');
  await save.click();
  await expect(dialog.getByTestId('background-save-outcome')).toHaveText('저장하면 v3 이 됩니다 — 저장 후에는 고칠 수 없습니다');
});

test('배경 편집기 → 재핀 — 끝점 끌기 + 저장 v2 · 솔루션은 핀을 지킨다 · 재핀 뒤 레이아웃 편집기 타일 = v2', async ({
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
  // 솔루션은 만들 때의 최신 버전(v1)을 핀한다(0045).
  const solRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: { name: solutionName, map_id: mapId, environment_profile: 'SIMULATION' },
  });
  expect(solRes.ok(), `solution seed (${solRes.status()})`).toBeTruthy();
  const solution = (await solRes.json()) as { id: string; map_version_id: string };
  expect(solution.map_version_id).toBe(v1);

  // ── 끝점 끌기 = 왼쪽 벽의 위 끝 (0, 6) → (0.5, 5): 붙을 끝점 · 변이 없으니 격자 0.1 m 에 맞는다 ──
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
  // 어느 쪽이 「시작점」인지는 도면이 정한다 — 옮긴 끝이 (0.5, 5) 이고 다른 끝은 (0, 0) 그대로다.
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
  ).json()) as { items: Array<{ id: string; version_no: number }> };
  const v2 = listed.items[0].id;
  expect(listed.items.map((v) => v.version_no)).toEqual([2, 1]);

  // ── 무음 전파 없음: 새 버전이 서도 솔루션의 핀은 v1 이다 ───────────────────────
  const pinned = async () =>
    ((await (await request.get(`/api/v1/solutions/${solution.id}`, auth)).json()) as { map_version_id: string }).map_version_id;
  expect(await pinned()).toBe(v1);

  // ── 「배경 업데이트」 = 명시적 재핀(화면 낱말 「배경 바꾸기」) ───────────────────────
  await page.goto(`/solutions/${solution.id}`);
  await page.getByRole('button', { name: '배경 업데이트' }).click();
  await expect(dialog.getByText('배경 업데이트', { exact: true })).toBeVisible();
  await dialog.getByRole('combobox').click();
  // 버전 항목 = 「v{n} · 날짜 (최신)」 — 해시는 싣지 않는다.
  await page.getByRole('option', { name: /^v2 · \d{4}-\d{2}-\d{2} \(최신\)$/ }).click();
  // 고른 버전 = 발행자 · 출처(시안) — v2 는 편집기가 발행했다.
  await expect(dialog.getByTestId('repin-selected')).toContainText('· 편집기 ·');
  await dialog.getByRole('button', { name: '배경 바꾸기', exact: true }).click();
  await expect(page.getByText('배경 버전을 바꿨습니다')).toBeVisible();
  expect(await pinned()).toBe(v2);

  // ── 레이아웃 편집기의 바닥 타일이 v2 에서 온다 ─────────────────────────────────
  const tiles: string[] = [];
  page.on('request', (req) => {
    if (req.url().includes(`/maps/${mapId}/versions/`) && req.url().includes('/tiles/')) tiles.push(req.url());
  });
  await page.goto(`/solutions/${solution.id}/layout`);
  await expect.poll(() => tiles.some((url) => url.includes(`/versions/${v2}/tiles/`)), { timeout: 20_000 }).toBe(true);
  expect(tiles.filter((url) => url.includes(`/versions/${v1}/tiles/`))).toEqual([]);
});

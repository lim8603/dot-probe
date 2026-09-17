/**
 * 배경 편집기 E2E (TASK-175 S1 · ADR-064).
 *
 * 커버 흐름: DXF v1 시드 → 배경 상세 「편집기 열기」 → 페이지가 편집기로 교체 → 보정 셋
 * (θ 직접 입력 · 두 점 스케일 · 원점 집기) → 되돌리기 → 닫기 확인 → 「저장」 = v2 발행 →
 * 같은 행 · 「버전」 탭으로 복귀 → **API 로 CRS 반영 확인** → v2 에서 다시 열기.
 *
 * 데이터소스 = `/maps/{id}/versions/{v}/source` · `/maps/{id}/versions/vector`.
 */
import type { Page } from '@playwright/test';
import { apiToken, rowByName } from './helpers';
import { expect, test } from './fixtures';
import { publishBackgroundVersion } from './background';

interface BackgroundTestHook {
  map: { getPixelFromCoordinate(coordinate: number[]): number[] | null };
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
  await expect(editor.getByTestId('calibrate-unit')).toContainText('0.001 m');
  const save = editor.getByTestId('background-editor-save');
  await expect(save).toBeDisabled();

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
  await expect(editor.getByTestId('calibrate-rotation')).toHaveValue('-1.4');
  await expect(editor.getByTestId('calibrate-unit')).toContainText('0.002 m');
  await editor.getByTestId('background-editor-close').click();
  await expect(page).toHaveURL(/\/master\/backgrounds$/);
  await expect(page.getByTestId('background-open-editor')).toBeVisible();
});

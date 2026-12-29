/**
 * Layout editor E2E.
 *
 * Flow: seed background + solution -> open the editor -> OpenLayers canvas renders ->
 * draw a zone -> edit properties -> save -> **check the stored result over the API** -> undo/redo.
 *
 * The seeded backgrounds have no published version, so the canvas floor has no tiles; the
 * checks cover OL drawing and editing the overlay in metre coordinates.
 */
import type { APIRequestContext, Page } from '@playwright/test';

import { isKernelFile, apiToken, clickMapUntil, selectTool, waitForNodeHitTestable } from './helpers';
import { expect, forceDeletePath, test } from './fixtures';
import { SEED } from './seed-data';

interface SeedZone {
  id: string;
  name: string;
  taxonomy: string;
  polygon: number[][];
}

interface Seed {
  solutionId: string;
  mapId: string;
  mapName: string;
  solutionName: string;
}

/**
 * Switches to the zone tool and waits until it is **actually attached**. A click right
 * after pressing the tool lands before OL Draw attaches and a whole vertex is lost
 * (observed). The hint text changing is the attached signal.
 */
async function selectZoneTool(page: Page): Promise<void> {
  await page.getByRole('button', { name: '영역 그리기' }).click();
  await expect(page.getByText('클릭으로 점 추가, 더블클릭으로 완성, Esc 취소')).toBeVisible();
}

/**
 * Draws a polygon with a pause between clicks. Without it the browser merges the clicks
 * into a double click and OL Draw finishes before it has every vertex (observed).
 */
async function drawPolygon(page: Page, points: [number, number][]): Promise<void> {
  for (const [x, y] of points) {
    await page.mouse.click(x, y);
    await page.waitForTimeout(120);
  }
  const [lastX, lastY] = points[points.length - 1];
  await page.mouse.dblclick(lastX, lastY);
}

/**
 * Accessor for the DEV-only canvas test hook (`__probeLayoutTest`, LayoutCanvas).
 *
 * Canvas Modify checks cannot aim at a vertex without the world -> screen transform. OL
 * Modify's grip tolerance is 10 px, so a click "somewhere near" would make the probe
 * vacuous (a miss normally does nothing).
 */
interface LayoutTestHook {
  map: { getPixelFromCoordinate(coordinate: number[]): number[] | null };
  zones: {
    getFeatures(): { getGeometry(): { getCoordinates(): number[][][] } }[];
  };
}

/** Page coordinates of a world point; OL pixels are viewport-relative, so the offset is added. */
async function worldToScreen(page: Page, world: [number, number]): Promise<[number, number]> {
  const viewport = page.getByTestId('layout-canvas').locator('.ol-viewport').first();
  const box = (await viewport.boundingBox())!;
  const pixel = await page.evaluate(
    ([x, y]) =>
      (
        window as unknown as { __probeLayoutTest?: LayoutTestHook }
      ).__probeLayoutTest?.map.getPixelFromCoordinate([x, y]) ?? null,
    world,
  );
  expect(pixel, 'layout DEV test hook exposes the map').not.toBeNull();
  return [box.x + pixel![0], box.y + pixel![1]];
}

/** Outer ring of the first zone (world m), compared before and after a Modify probe. */
async function zoneRing(page: Page): Promise<number[][]> {
  return page.evaluate(
    () =>
      (window as unknown as { __probeLayoutTest?: LayoutTestHook }).__probeLayoutTest!.zones
        .getFeatures()[0]!
        .getGeometry()
        .getCoordinates()[0],
  );
}

/** Drags at a zone vertex; with Modify attached the geometry changes. */
async function dragZoneVertex(page: Page, vertex: [number, number]): Promise<void> {
  const [vx, vy] = await worldToScreen(page, vertex);
  await page.mouse.move(vx, vy);
  await page.mouse.down();
  await page.mouse.move(vx + 60, vy + 40, { steps: 5 });
  await page.mouse.up();
}

async function seedSolution(
  request: APIRequestContext,
  auth: { headers: Record<string, string> },
  label: string,
  zones?: SeedZone[],
): Promise<Seed> {
  const mapName = `e2e-editor-bg-${label}`;
  const solutionName = `e2e-editor-sol-${label}`;
  // The names are fixed, so same-named rows left by an earlier crashed run are reclaimed
  // first. afterEach runs even when a test fails, but not when the process dies.
  await reclaimByName(request, auth, solutionName, mapName);
  const mapRes = await request.post('/api/v1/maps', { ...auth, data: { name: mapName } });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const map = (await mapRes.json()) as { id: string };

  // Register the seed as soon as the map exists and fill the same object afterwards, so an
  // expect failure in a later step still reaches afterEach cleanup.
  const seed: Seed = { solutionId: '', mapId: map.id, mapName, solutionName };
  pendingSeeds.push(seed);

  // The world pack is a promotion output, so the seed does not make one (ADR-067); the editor works on a draft.
  const solRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: {
      name: solutionName,
      map_id: map.id,
      environment_profile: 'SIMULATION',
    },
  });
  expect(solRes.ok(), `solution seed (${solRes.status()})`).toBeTruthy();
  seed.solutionId = ((await solRes.json()) as { id: string }).id;

  if (zones) {
    const overlayRes = await request.put(`/api/v1/solutions/${seed.solutionId}/overlay`, {
      ...auth,
      data: { data: { zones } },
    });
    expect(overlayRes.ok(), `overlay seed (${overlayRes.status()})`).toBeTruthy();
  }

  return seed;
}

/**
 * Force-deletes same-named rows left by an earlier run.
 *
 * Ownership sets the order: the solution pins the background, so the solution must go
 * first or the background delete is blocked with 409. The list filter is `ILIKE '%v%'`,
 * so **an exact-match re-filter is required**.
 */
async function reclaimByName(
  request: APIRequestContext,
  auth: { headers: Record<string, string> },
  solutionName: string,
  mapName: string,
): Promise<void> {
  for (const [entity, field, value] of [
    ['solutions', 'name', solutionName],
    ['maps', 'name', mapName],
  ] as const) {
    const params = new URLSearchParams({
      page: '0',
      page_size: '100',
      [`filter[${field}]`]: value,
    });
    const res = await request.get(`/api/v1/${entity}?${params.toString()}`, auth);
    if (!res.ok()) continue;
    const body = (await res.json()) as { items?: Array<Record<string, unknown>> };
    for (const item of body.items ?? []) {
      if (item[field] !== value || typeof item.id !== 'string') continue;
      const del = await request.delete(forceDeletePath(entity, item.id), auth);
      expect(del.ok(), `reclaim ${entity} "${value}" (${del.status()})`).toBeTruthy();
    }
  }
}

/**
 * Cleanup runs in afterEach, not in the test body, so a red run from an expect failure
 * midway does not accumulate seeds. Tests in one file run sequentially in one worker,
 * so module state is enough.
 */
const pendingSeeds: Seed[] = [];

test.afterEach(async ({ request }) => {
  if (pendingSeeds.length === 0) return;
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  while (pendingSeeds.length > 0) {
    await teardownSeed(request, auth, pendingSeeds.pop()!);
  }
});

/**
 * Tears down in reverse seed order: the solution first so nothing pins the background,
 * then the map.
 */
async function teardownSeed(
  request: APIRequestContext,
  auth: { headers: Record<string, string> },
  seed: Seed,
): Promise<void> {
  // Delete failures are asserted; staying silent would let leftover seeds pile up again
  // unnoticed. Symmetric with the seed (expect.ok).
  // An empty solutionId means the seed failed before creating the solution; delete only the map.
  if (seed.solutionId) {
    const sol = await request.delete(`/api/v1/solutions/${seed.solutionId}`, auth);
    expect(sol.ok(), `teardown solution (${sol.status()})`).toBeTruthy();
  }
  const map = await request.delete(`/api/v1/maps/${seed.mapId}`, auth);
  expect(map.ok(), `teardown map (${map.status()})`).toBeTruthy();
}

test('layout editor - OL canvas render + background pin + status bar', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'render', [
    {
      id: 'z1',
      name: '픽존 A',
      taxonomy: 'work',
      polygon: [
        [100, 100],
        [260, 100],
        [260, 220],
        [100, 220],
      ],
    },
    {
      id: 'z2',
      name: '통로 1',
      taxonomy: 'route',
      polygon: [
        [320, 400],
        [700, 400],
        [700, 460],
        [320, 460],
      ],
    },
  ]);

  await page.goto(`/solutions/${seed.solutionId}/layout`);

  // OpenLayers really mounted: viewport and canvas element.
  const canvasHost = page.getByTestId('layout-canvas');
  await expect(canvasHost).toBeVisible();
  await expect(canvasHost.locator('.ol-viewport canvas').first()).toBeVisible();

  // Header: solution name + background pin; where the background is changed is in the pin's tooltip.
  await expect(page.getByText(seed.solutionName)).toBeVisible();
  const backgroundPin = page.getByTestId('background-pin');
  await expect(backgroundPin).toContainText(`배경 ${seed.mapName}`);
  await backgroundPin.hover();
  await expect(page.getByRole('tooltip')).toContainText('배경 업데이트');
  await page.mouse.move(0, 0);
  // How-to text lives in the "?" guide, not the body.
  await expect(page.getByRole('button', { name: '페이지 안내' })).toBeVisible();

  // The layer panel reads the seeded zone count.
  await expect(page.getByTestId('zones-layer-count')).toHaveText('2');

  // Status bar: nothing selected at first, and metre coordinates update as the pointer moves.
  await expect(page.getByText('선택: 없음')).toBeVisible();
  const box = (await canvasHost.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await expect(page.getByText(/x: [\d.]+, y: [\d.]+ \(m\)/)).toBeVisible();

  // Minimap collapse toggle. The minimap is pinned bottom-left and covers whatever is there,
  // so the user must be able to put it away, and **that choice must survive a reload**;
  // otherwise it has to be collapsed on every visit.
  const minimap = canvasHost.locator('.ol-overviewmap');
  await expect(minimap).toBeVisible();
  const collapse = page.getByRole('button', { name: '미니맵 접기' });
  await expect(collapse).toHaveAttribute('aria-expanded', 'true');
  // An expanded minimap really takes space (as opposed to only its button remaining).
  expect((await minimap.boundingBox())!.width).toBeGreaterThan(100);

  await collapse.click();
  const expand = page.getByRole('button', { name: '미니맵 펼치기' });
  await expect(expand).toHaveAttribute('aria-expanded', 'false');
  expect((await minimap.boundingBox())!.width).toBeLessThan(60);

  await page.reload();
  await expect(canvasHost.locator('.ol-viewport canvas').first()).toBeVisible();
  // Collapse persists in localStorage, but every test gets a fresh context from
  // `storageState`, so it does not leak into later tests; no need to restore it.
  await expect(page.getByRole('button', { name: '미니맵 펼치기' })).toBeVisible();
});

test('layout editor - draw zone -> edit properties -> save -> stored on the server', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'draw');

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  const box = (await canvas.boundingBox())!;

  // Zone tool -> three polygon points + double click to finish.
  await selectZoneTool(page);
  await drawPolygon(page, [
    [box.x + box.width * 0.25, box.y + box.height * 0.25],
    [box.x + box.width * 0.6, box.y + box.height * 0.25],
    [box.x + box.width * 0.6, box.y + box.height * 0.45],
  ]);

  // Finishing a drawing selects the new zone and fills the property panel.
  const nameField = page.getByLabel('이름');
  await expect(nameField).toHaveValue('새 영역');
  await expect(page.getByText(/선택: 영역 "새 영역"/)).toBeVisible();
  await expect(page.getByText('변경사항 있음')).toBeVisible();

  // Property edit: name and class.
  await nameField.fill('픽존 A');
  await page.getByRole('combobox', { name: '분류' }).click();
  await page.getByRole('option', { name: '충전 영역' }).click();

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();

  // Check the server copy over the API, not the editor state.
  const saved = await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth);
  expect(saved.ok()).toBeTruthy();
  const doc = (await saved.json()) as {
    version: number;
    data: { zones: { name: string; taxonomy: string; polygon: number[][] }[] };
  };
  expect(doc.version).toBe(1);
  expect(doc.data.zones).toHaveLength(1);
  expect(doc.data.zones[0].name).toBe('픽존 A');
  expect(doc.data.zones[0].taxonomy).toBe('charge');
  expect(doc.data.zones[0].polygon.length).toBeGreaterThanOrEqual(3);
});

test('layout editor - equipment that cannot be read and a save that fails say why', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'refused');
  await page.route('**/api/v1/equipments?*', (route) =>
    route.fulfill({ status: 500, json: { error: 'the equipment is locked' } }),
  );
  await page.route('**/api/v1/solutions/*/overlay', (route) =>
    route.request().method() === 'PUT'
      ? route.fulfill({ status: 500, json: { error: 'the overlay is locked' } })
      : route.continue(),
  );
  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  await page.getByTestId('editor-panel-tabs').getByRole('button', { name: '배치' }).click();
  await expect(page.getByText('설비 목록을 불러오지 못했습니다: the equipment is locked')).toBeVisible();

  const box = (await canvas.boundingBox())!;
  await selectZoneTool(page);
  await drawPolygon(page, [
    [box.x + box.width * 0.25, box.y + box.height * 0.25],
    [box.x + box.width * 0.6, box.y + box.height * 0.25],
    [box.x + box.width * 0.6, box.y + box.height * 0.45],
  ]);
  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('오버레이 저장에 실패했습니다: the overlay is locked')).toBeVisible();
  // Nothing was saved, so what was drawn is still a change to save.
  await expect(page.getByText('변경사항 있음')).toBeVisible();
});

test('layout editor - undo/redo reverts a drawing', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'undo', [
    {
      id: 'z1',
      name: '기존 존',
      taxonomy: 'work',
      polygon: [
        [100, 100],
        [260, 100],
        [260, 220],
      ],
    },
  ]);

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();

  const zoneCount = page.getByTestId('zones-layer-count');
  await expect(zoneCount).toHaveText('1');

  const box = (await canvas.boundingBox())!;
  await selectZoneTool(page);
  // Use fractions of the canvas size; fixed pixels fall outside on narrow runs.
  await drawPolygon(page, [
    [box.x + box.width * 0.55, box.y + box.height * 0.55],
    [box.x + box.width * 0.8, box.y + box.height * 0.55],
    [box.x + box.width * 0.8, box.y + box.height * 0.75],
  ]);
  await expect(zoneCount).toHaveText('2');

  await page.getByRole('button', { name: '되돌리기' }).click();
  await expect(zoneCount).toHaveText('1');

  await page.getByRole('button', { name: '다시 실행' }).click();
  await expect(zoneCount).toHaveText('2');
});

test('layout editor - unsaved changes are confirmed before leaving and "Close" returns to the solution', async ({
  page,
  request,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'leave');
  const editorUrl = new RegExp(`/solutions/${seed.solutionId}/layout$`);
  const detailUrl = new RegExp(`/solutions/${seed.solutionId}$`);
  const unsaved = page.getByText('저장하지 않은 변경이 있습니다 — 나가면 사라집니다');
  const canvas = page.getByTestId('layout-canvas');

  // Opened from solution detail inside the app, so Back is a history move within the same page.
  const openAndPlaceNode = async () => {
    await page.getByRole('button', { name: '레이아웃 편집', exact: true }).click();
    await expect(page).toHaveURL(editorUrl);
    await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
    const box = (await canvas.boundingBox())!;
    await selectTool(page, '노드', '클릭으로 노드 배치, Esc 취소');
    await page.mouse.click(box.x + box.width * 0.4, box.y + box.height * 0.5);
    await expect(page.getByTestId('nodes-layer-count')).toHaveText('1');
  };

  await page.goto(`/solutions/${seed.solutionId}`);
  await openAndPlaceNode();
  // A new node id is a kind prefix plus a serial; the status line reads that name.
  await expect(page.getByText('선택: 노드 "N-001"')).toBeVisible();

  // The editor takes the whole window: no menu or app bar to leave through.
  await expect(page.locator('[data-nav="desktop"]')).toHaveCount(0);
  await expect(page.getByRole('banner')).toHaveCount(0);

  // The browser's Back asks first too; cancelling stays with the node, and asks again next time.
  await page.goBack();
  await expect(unsaved).toBeVisible();
  await page.getByRole('button', { name: '취소' }).click();
  await expect(unsaved).toBeHidden();
  await expect(page).toHaveURL(editorUrl);
  await expect(page.getByTestId('nodes-layer-count')).toHaveText('1');

  // "Close" asks first; cancelling stays.
  await page.getByTestId('layout-editor-close').click();
  await expect(unsaved).toBeVisible();
  await page.getByRole('button', { name: '취소' }).click();
  await expect(page).toHaveURL(editorUrl);

  // Discarding returns to solution detail.
  await page.getByTestId('layout-editor-close').click();
  await page.getByTestId('layout-editor-discard').click();
  await expect(page).toHaveURL(detailUrl);

  // Back, discarding, goes on to where Back was going.
  await openAndPlaceNode();
  await page.goBack();
  await expect(unsaved).toBeVisible();
  await page.getByTestId('layout-editor-discard').click();
  await expect(page).toHaveURL(detailUrl);
});

test('layout editor - place nodes -> connect a link -> save -> stored on the server', async ({
  page,
  request,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'route');

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  const box = (await canvas.boundingBox())!;
  const p1: [number, number] = [box.x + box.width * 0.3, box.y + box.height * 0.4];
  const p2: [number, number] = [box.x + box.width * 0.65, box.y + box.height * 0.4];

  // Place two nodes; the tool stays active, so consecutive clicks place them.
  await selectTool(page, '노드', '클릭으로 노드 배치, Esc 취소');
  const nodeCount = page.getByTestId('nodes-layer-count');
  await page.mouse.click(...p1);
  await expect(nodeCount).toHaveText('1');
  await page.mouse.click(...p2);
  await expect(nodeCount).toHaveText('2');

  // Connect a link. singleclick waits to rule out a double click, so the clicks are spaced.
  await selectTool(page, '링크', '노드 → 노드 순서로 클릭해 연결, Esc 취소');
  const linkCount = page.getByTestId('links-layer-count');
  await page.mouse.click(...p1);
  await page.waitForTimeout(400);
  await page.mouse.click(...p2);
  await expect(linkCount).toHaveText('1');

  // The new link is selected and its property card appears; links are one-way, so there is no direction field (ADR-072).
  await expect(page.getByLabel('제한 속도')).toBeVisible();
  await expect(page.getByLabel('방향')).toHaveCount(0);

  // How the link is driven (ADR-094): backing along it, no turning on the spot, precise.
  await page.getByRole('combobox', { name: '자세' }).click();
  await page.getByRole('option', { name: '후진' }).click();
  await page.getByRole('switch', { name: '제자리 회전' }).click();
  await page.getByRole('switch', { name: '정밀 주행' }).click();

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();

  // Check the server copy over the API, not the editor state.
  const saved = await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth);
  expect(saved.ok()).toBeTruthy();
  const doc = (await saved.json()) as {
    data: {
      nodes: { id: string; position: { x: number; y: number } }[];
      links: { from: string; to: string; drive?: { orientation?: number; rotation_allowed?: boolean; precise?: boolean } }[];
    };
  };
  expect(doc.data.nodes).toHaveLength(2);
  expect(doc.data.links).toHaveLength(1);
  expect(doc.data.links[0].drive?.orientation).toBeCloseTo(Math.PI);
  expect(doc.data.links[0].drive).toMatchObject({ rotation_allowed: false, precise: true });
  // Links are one-way (ADR-072); the old `direction` field is not written.
  expect(doc.data.links[0]).not.toHaveProperty('direction');
  const nodeIds = doc.data.nodes.map((n) => n.id);
  expect(nodeIds).toContain(doc.data.links[0].from);
  expect(nodeIds).toContain(doc.data.links[0].to);

  // Deleting a selected node takes its links along (batch command) and one undo restores
  // both: one user action = one history entry. p1 is where the node was just placed, so the
  // re-click is sure to hit it.
  await selectTool(page, '선택');
  await page.mouse.click(...p1);
  await expect(page.getByText(/선택: 노드/)).toBeVisible();
  await page.getByTestId('node-card').getByRole('button', { name: '삭제' }).click();
  await expect(nodeCount).toHaveText('1');
  await expect(linkCount).toHaveText('0');

  await page.getByRole('button', { name: '되돌리기' }).click();
  await expect(nodeCount).toHaveText('2');
  await expect(linkCount).toHaveText('1');
});

test('layout editor - wait models: a node in a wait zone follows the zone, sets its own list, and the zone picks it', async ({
  page,
  request,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const params = new URLSearchParams({ page: '0', page_size: '100', 'filter[name]': SEED.robotModel });
  const models = (await (await request.get(`/api/v1/robot-models?${params.toString()}`, auth)).json()) as {
    items: { id: string; name: string }[];
  };
  const modelId = models.items.find((m) => m.name === SEED.robotModel)?.id;
  expect(modelId, 'seeded robot model').toBeTruthy();
  // A wait zone over the whole canvas, so a node placed anywhere stands in it.
  const zone = {
    id: 'wait-e2e',
    name: 'wait-e2e',
    taxonomy: 'wait',
    polygon: [
      [-1000, -1000],
      [1000, -1000],
      [1000, 1000],
      [-1000, 1000],
    ],
    wait_models: [modelId!],
  };
  const seed = await seedSolution(request, auth, 'wait', [zone]);

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  const box = (await canvas.boundingBox())!;
  const p1: [number, number] = [box.x + box.width * 0.4, box.y + box.height * 0.4];
  const empty: [number, number] = [box.x + box.width * 0.7, box.y + box.height * 0.7];

  await selectTool(page, '노드', '클릭으로 노드 배치, Esc 취소');
  await page.mouse.click(...p1);
  await expect(page.getByTestId('nodes-layer-count')).toHaveText('1');
  await selectTool(page, '선택');
  await page.mouse.click(...p1);
  await expect(page.getByText(/선택: 노드/)).toBeVisible();

  // Inside the wait zone the node follows the zone's list.
  const inForce = page.getByTestId('node-wait-in-force');
  await expect(inForce).toContainText(SEED.robotModel);
  await expect(inForce).toContainText('구역 · wait-e2e');

  // Its own list takes over.
  const chip = page.getByTestId('node-wait-models').getByRole('button', { name: SEED.robotModel });
  await expect(chip).toHaveAttribute('aria-pressed', 'false');
  await chip.click();
  await expect(chip).toHaveAttribute('aria-pressed', 'true');
  await expect(inForce).toContainText('노드');
  await expect(inForce).not.toContainText('구역 · wait-e2e');

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();
  const saved = await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth);
  expect(saved.ok()).toBeTruthy();
  const doc = (await saved.json()) as {
    data: { nodes: { id: string; wait_models?: string[] }[]; zones: { id: string; wait_models?: string[] }[] };
  };
  expect(doc.data.nodes).toHaveLength(1);
  expect(doc.data.nodes[0].wait_models).toEqual([modelId]);
  expect(doc.data.zones.find((z) => z.id === 'wait-e2e')?.wait_models).toEqual([modelId]);

  // The zone counts the node set apart and selects it.
  await page.mouse.click(...empty);
  const own = page.getByTestId('zone-wait-own-nodes');
  await expect(own).toContainText('1곳');
  await own.getByRole('button', { name: '고르기' }).click();
  await expect(page.getByText(/선택: 노드/)).toBeVisible();
  await expect(page.getByTestId('node-wait-models')).toBeVisible();
});

test('layout editor - place ports and equipment -> save -> stored on the server', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'place');

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  const box = (await canvas.boundingBox())!;

  // A port attaches to a **contact node**, not to coordinates, so place a node first.
  const nodeAt: [number, number] = [box.x + box.width * 0.2, box.y + box.height * 0.7];
  await selectTool(page, '노드', '클릭으로 노드 배치, Esc 취소');
  await page.mouse.click(...nodeAt);
  await expect(page.getByTestId('nodes-layer-count')).toHaveText('1');
  await waitForNodeHitTestable(page, nodeAt);

  // Equipment = **pick and place** a master data instance (ADR-062; the editor never creates
  // instances). This spec registers one instance and deletes it at the end. It is placed
  // before the ports so it can be their owning equipment candidate.
  const unitName = `e2e-layout-unit-${Date.now()}`;
  const typeRes = await request.get(
    '/api/v1/equipment-types?filter[kind]=Charger&filter[is_system]=true',
    auth,
  );
  const chargerTypeId = ((await typeRes.json()) as { items: { id: string }[] }).items[0].id;
  const unitRes = await request.post('/api/v1/equipments', {
    ...auth,
    data: { name: unitName, type_id: chargerTypeId },
  });
  expect(unitRes.ok(), `unit seed (${unitRes.status()})`).toBeTruthy();
  const unitId = ((await unitRes.json()) as { id: string }).id;

  // The placement tab is the editor's first tab. Placing the node switched to the overlay
  // tab, so go back. The order is **pick, then click the drawing**.
  await page.getByTestId('editor-panel-tabs').getByRole('button', { name: '배치' }).click();
  const picker = page.getByTestId('equipment-picker');
  await expect(picker).toBeVisible();
  const unitRow = page.getByTestId('equipment-picker-row').filter({ hasText: unitName });
  await expect(unitRow.getByText('미배치')).toBeVisible();
  // No status line before picking; how-to text lives in the "?" guide.
  await expect(page.getByTestId('equipment-picker-status')).toHaveCount(0);
  await unitRow.click();
  await expect(page.getByTestId('equipment-picker-status')).toContainText(unitName);
  await expect(page.getByText('도면을 눌러 고른 설비를 놓습니다, Esc 취소')).toBeVisible();
  await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.7);
  await expect(page.getByTestId('equipments-layer-count')).toHaveText('1');
  // The placement is selected and the card shows the instance read-only: no name or type fields (and no explanatory sentence).
  await expect(page.getByTestId('equipment-card')).toContainText(unitName);
  await expect(page.getByLabel('설비 타입')).toHaveCount(0);

  // Clicking the same node twice stacks two levels, like a multi-level rack. Check one level
  // at a time; a total alone cannot tell which click was lost.
  // The map click that placed the equipment folds any click within 250 ms into a double click
  // (OL `singleclick` emulation). A person cannot click that fast but a test can (placement
  // click -> panel row -> tool switch -> node click finished inside 200 ms).
  await page.waitForTimeout(300);
  await selectTool(page, '포트', '노드를 클릭해 포트 추가, Esc 취소');
  const portCount = page.getByTestId('ports-layer-count');
  await waitForNodeHitTestable(page, nodeAt);
  await page.mouse.click(...nodeAt);
  await expect(portCount).toHaveText('1');

  // Port ownership (ADR-060): the level-1 port just created is selected. Until an owner is set
  // the panel says a job template cannot target it; set the owner to the placement just made.
  // Only a problem gets a line under the header; the reason sentence is in the tooltip.
  const ownerMissing = page.getByTestId('port-card').getByText('소유 설비 없음');
  await expect(ownerMissing).toBeVisible();
  await page.getByRole('combobox', { name: '소유 설비' }).click();
  await page.getByRole('option', { name: `${unitName} · 포트 0개` }).click();
  await expect(ownerMissing).toHaveCount(0);

  // The same spot is clicked again, so wait clear of the browser's double-click window: OL
  // `singleclick` never fires when a double click follows.
  await page.waitForTimeout(700);
  await page.mouse.click(...nodeAt);
  await expect(portCount).toHaveText('2');
  // The status bar names the selected port with its level.
  await expect(page.getByText(/^선택: .* · 2단"$/)).toBeVisible();

  // "Enabled" is a placement override (ADR-066); switching off the level-2 port just created
  // must be carried in the overlay.
  await page.getByRole('switch', { name: '사용' }).click();

  // Negative control: clicking empty space with no node adds no port. A port with only
  // coordinates would give the router a destination it cannot reach.
  await page.mouse.click(box.x + box.width * 0.8, box.y + box.height * 0.3);
  await expect(page.getByTestId('ports-layer-count')).toHaveText('2');

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();

  const saved = await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth);
  const doc = (await saved.json()) as {
    data: {
      nodes: { id: string }[];
      ports: { node_id: string; level?: number; equip_id?: string; enabled?: boolean }[];
      equipments: { id: string; equipment_id?: string; label?: string; equipment_type: string }[];
    };
  };
  expect(doc.data.ports).toHaveLength(2);
  // Both ports point at **the same node**, stacked as levels 1 and 2.
  const nodeId = doc.data.nodes[0].id;
  expect(doc.data.ports.every((p) => p.node_id === nodeId)).toBeTruthy();
  expect(doc.data.ports.map((p) => p.level).sort()).toEqual([1, 2]);
  // Only the level-1 port has an owner; it points at the placement id, and level 2 stays a physical-only port.
  const byLevel = Object.fromEntries(doc.data.ports.map((p) => [p.level, p]));
  expect(byLevel[1].equip_id).toBe(doc.data.equipments[0].id);
  expect(byLevel[2].equip_id).toBeUndefined();
  // Only the disabled port carries the value; an enabled port follows the instance and canonical defaults with no override.
  expect(byLevel[2].enabled).toBe(false);
  expect(byLevel[1].enabled).toBeUndefined();
  expect(doc.data.equipments).toHaveLength(1);
  // The saved placement points at the instance, and GET fills name and kind from the instance.
  expect(doc.data.equipments[0].equipment_id).toBe(unitId);
  expect(doc.data.equipments[0].label).toBe(unitName);
  expect(doc.data.equipments[0].equipment_type).toBe('Charger');

  // A placed instance cannot be deleted (409); it must come off the drawing first. afterEach
  // tears down the solution, so here the placement is removed and the instance deleted normally.
  const blocked = await request.delete(`/api/v1/equipments/${unitId}`, auth);
  expect(blocked.status()).toBe(409);
  const unplaced = await request.put(`/api/v1/solutions/${seed.solutionId}/overlay`, {
    ...auth,
    // Removing the placement also releases ports that name it as owner; the server rejects a
    // dangling owner (`equip_id`) on save (ADR-060).
    data: {
      data: {
        ...doc.data,
        equipments: [],
        ports: doc.data.ports.map((p) => ({ ...p, equip_id: undefined })),
      },
    },
  });
  expect(unplaced.ok(), `unplace (${unplaced.status()})`).toBeTruthy();
  const gone = await request.delete(`/api/v1/equipments/${unitId}`, auth);
  expect(gone.status(), `unit delete (${gone.status()})`).toBe(204);
});

/**
 * An instance port offset edited in the editor goes to the equipment instance on the
 * editor's single "Save". Saving the overlay strips instance-derived keys, so without this
 * flow the value would be silently lost. The case of editing right after placing (a port
 * missing from the baseline) is exercised on purpose.
 */
test('layout editor - an edited instance port offset is written to the instance on save', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'unit-offset');

  // A type declaring one port (A1) and an instance of it.
  const stamp = Date.now();
  const typeRes = await request.post('/api/v1/equipment-types', {
    ...auth,
    data: {
      name: `e2e-m2-type-${stamp}`,
      kind: 'Conveyor',
      ports: { rows: 1, cols: 1, levels: 1, cells: [{ id: 'A1', row: 0, col: 0, level: 0, enabled: true }] },
    },
  });
  expect(typeRes.ok(), `type seed (${typeRes.status()})`).toBeTruthy();
  const typeId = ((await typeRes.json()) as { id: string }).id;
  const unitName = `e2e-m2-unit-${stamp}`;
  const unitRes = await request.post('/api/v1/equipments', { ...auth, data: { name: unitName, type_id: typeId } });
  expect(unitRes.ok(), `unit seed (${unitRes.status()})`).toBeTruthy();
  const unitId = ((await unitRes.json()) as { id: string }).id;

  try {
    await page.goto(`/solutions/${seed.solutionId}/layout`);
    const canvas = page.getByTestId('layout-canvas');
    await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
    const box = (await canvas.boundingBox())!;

    // Pick the instance in the placement tab (the editor's first tab) and click the drawing to place it; its ports come along.
    await expect(page.getByTestId('equipment-picker')).toBeVisible();
    await page.getByTestId('equipment-picker-row').filter({ hasText: unitName }).click();
    await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.5);
    await expect(page.getByTestId('equipments-layer-count')).toHaveText('1');
    await expect(page.getByTestId('ports-layer-count')).toHaveText('1');

    // A node for the port's contact node, then the placement selected again.
    await selectTool(page, '노드', '클릭으로 노드 배치, Esc 취소');
    await page.mouse.click(box.x + box.width * 0.3, box.y + box.height * 0.3);
    await expect(page.getByTestId('nodes-layer-count')).toHaveText('1');
    await selectTool(page, '선택');
    await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.5);
    await expect(page.getByTestId('equipment-unit-ports')).toBeVisible();

    // Picking A1 in the equipment card's port display opens the port card; the offset is editable there too.
    await page.getByTestId('equipment-unit-ports').getByRole('button', { name: 'A1' }).click();
    await expect(page.getByTestId('port-unit-card')).toContainText('A1');
    // The contact node of an equipment port is a dock: picking it marks the node (ADR-094).
    await page.getByTestId('port-contact-node').click();
    await page.getByRole('option').first().click();
    await page.getByLabel('오프셋 X').fill('120');
    await page.getByLabel('오프셋 Y').fill('0');
    await page.getByLabel('오프셋 Z').fill('900');

    await page.getByRole('button', { name: '저장', exact: true }).click();
    await expect(page.getByText('저장됨', { exact: true })).toBeVisible();
    const unit = (await (await request.get(`/api/v1/equipments/${unitId}`, auth)).json()) as {
      ports: { id: string; contact_offset?: { x: number; y: number; z: number } }[];
    };
    expect(unit.ports[0]).toMatchObject({ id: 'A1', contact_offset: { x: 120, y: 0, z: 900 } });
    const overlay = (await (await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth)).json()) as {
      data: { nodes: { constraints?: string[] }[] };
    };
    expect(overlay.data.nodes[0].constraints).toEqual(expect.arrayContaining(['dock', 'no-rotation']));
  } finally {
    // A placed instance cannot be deleted: remove the placement, then delete the instance and then the type.
    await request.put(`/api/v1/solutions/${seed.solutionId}/overlay`, {
      ...auth,
      data: { data: { zones: [], nodes: [], links: [], ports: [], equipments: [] } },
    });
    await request.delete(`/api/v1/equipments/${unitId}`, auth);
    await request.delete(`/api/v1/equipment-types/${typeId}`, auth);
  }
});

/** Drags between two screen points; Modify on a point feature grabs only when pressed on that point. */
async function drag(page: Page, from: [number, number], to: [number, number]): Promise<void> {
  await page.mouse.move(...from);
  await page.mouse.down();
  await page.mouse.move(to[0], to[1], { steps: 10 });
  await page.mouse.up();
}

/**
 * Editor overlay tidy-up: move lock, "enabled" and position input.
 *
 * Dragging starts with a positive control: unlock, see the node move, undo, then check that
 * the same drag with the lock on moves nothing (a negative check without a control is vacuous).
 */
test('layout editor - move lock, "enabled" and position input', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'overlay-tidy');

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  // On open = placement tab, move locked (not remembered).
  await expect(page.getByTestId('equipment-picker')).toBeVisible();
  const lock = page.getByTestId('move-lock');
  await expect(lock).toHaveText('이동 잠김');

  const box = (await canvas.boundingBox())!;
  const at: [number, number] = [box.x + box.width * 0.4, box.y + box.height * 0.5];
  await selectTool(page, '노드', '클릭으로 노드 배치, Esc 취소');
  await page.mouse.click(...at);
  await expect(page.getByTestId('nodes-layer-count')).toHaveText('1');
  // Placing switches to the overlay tab and shows the node's properties.
  const posX = page.getByTestId('node-pos-x');
  await expect(posX).toBeVisible();
  const x0 = await posX.inputValue();

  // Positive control: with the lock off, a drag moves the node.
  await selectTool(page, '선택');
  await waitForNodeHitTestable(page, at);
  await lock.click();
  await expect(lock).toHaveText('이동 가능');
  await drag(page, at, [at[0] + 80, at[1]]);
  await expect(posX).not.toHaveValue(x0);
  await page.getByRole('button', { name: '되돌리기' }).click();
  await expect(posX).toHaveValue(x0);

  // Locked, the same drag does not move the node (it only pans the map).
  await lock.click();
  await expect(lock).toHaveText('이동 잠김');
  await drag(page, at, [at[0] + 80, at[1]]);
  await expect(posX).toHaveValue(x0);

  // Position is typed per field as integer mm and applied once on Enter (the contract is m; the conversion is the implementation's).
  await posX.fill('12500');
  await posX.press('Enter');
  // "Enabled": when on there is only the switch; switching off shows the "not in use" text.
  const useRow = page.getByTestId('use-row');
  await expect(useRow).not.toContainText('사용 안 함');
  await useRow.getByRole('switch', { name: '사용' }).click();
  await expect(useRow).toContainText('사용 안 함');

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();
  const saved = await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth);
  const doc = (await saved.json()) as {
    data: { nodes: { position: { x: number }; enabled?: boolean }[] };
  };
  expect(doc.data.nodes[0].position.x).toBe(12.5);
  expect(doc.data.nodes[0].enabled).toBe(false);
});

/** Where node `id` stands on the canvas (world m), through the DEV test hook. */
async function nodeAt(page: Page, id: string): Promise<[number, number]> {
  return page.evaluate((nodeId) => {
    const hook = (
      window as unknown as {
        __probeLayoutTest: {
          nodes: { getFeatureById(id: string): { getGeometry(): { getCoordinates(): number[] } } | null };
        };
      }
    ).__probeLayoutTest;
    const [x, y] = hook.nodes.getFeatureById(nodeId)!.getGeometry().getCoordinates();
    return [x, y] as [number, number];
  }, id);
}

/** Where the port badge of node `id` is drawn, in world coordinates. */
async function portBadgeAt(page: Page, id: string): Promise<[number, number]> {
  return page.evaluate((nodeId) => {
    const hook = (
      window as unknown as {
        __probeLayoutTest: {
          ports: { getFeatureById(id: string): { getGeometry(): { getCoordinates(): number[] } } | null };
        };
      }
    ).__probeLayoutTest;
    const [x, y] = hook.ports.getFeatureById(nodeId)!.getGeometry().getCoordinates();
    return [x, y] as [number, number];
  }, id);
}

/**
 * Field adjustment (TASK-257): sites are seldom built as drawn, so nodes are picked by a box,
 * aligned from the tool dock, dragged together, nudged by the centimetre and the whole layout is
 * shifted and turned by numbers, each one undo step.
 */
test('layout editor - field adjustment: box pick, dock align, drag together, arrow nudges, move and turn', async ({
  page,
  request,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'field-adjust');
  const nodes = [
    { id: 'a', position: { x: 10, y: 10, theta: 0 }, constraints: [] },
    { id: 'b', position: { x: 20, y: 11, theta: 0 }, constraints: [] },
    { id: 'c', position: { x: 40, y: 30, theta: 0 }, constraints: [] },
  ];
  const put = await request.put(`/api/v1/solutions/${seed.solutionId}/overlay`, {
    ...auth,
    data: { data: { zones: [], nodes, links: [], ports: [{ id: 'P-a', node_id: 'a' }], equipments: [] } },
  });
  expect(put.ok()).toBeTruthy();

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  await selectTool(page, '선택');
  await page.getByTestId('move-lock').click();
  await expect(page.getByTestId('move-lock')).toHaveText('이동 가능');
  await waitForNodeHitTestable(page, await worldToScreen(page, [10, 10]));
  const undo = page.getByRole('button', { name: '되돌리기' });

  // The editor opens fitted to the whole map, where these three nodes sit a few pixels apart and a
  // box round them is too small to count as a drag: frame the nodes first.
  await page.evaluate(() => {
    const hook = (window as unknown as { __probeLayoutTest: { map: { getView(): { fit(extent: number[], options: object): void } } } })
      .__probeLayoutTest;
    hook.map.getView().fit([0, 0, 50, 40], { padding: [80, 80, 80, 80] });
  });
  await page.waitForTimeout(300);

  // Shift + drag draws a box: a and b are picked, c outside it is not.
  const corner1 = await worldToScreen(page, [25, 15]);
  const corner2 = await worldToScreen(page, [5, 5]);
  await page.keyboard.down('Shift');
  await drag(page, corner1, corner2);
  await page.keyboard.up('Shift');
  await expect(page.getByText(/선택: 노드 2개/)).toBeVisible();

  // The dock aligns them: top takes the larger y (y points up on the site).
  await page.locator('[data-dock-align="top"]').click();
  await expect.poll(async () => (await nodeAt(page, 'a'))[1]).toBeCloseTo(11, 6);

  // Dragging one picked node moves both by the same amount; one undo takes the drag back.
  const a0 = await nodeAt(page, 'a');
  const b0 = await nodeAt(page, 'b');
  const grip = await worldToScreen(page, a0);
  await drag(page, grip, [grip[0] + 60, grip[1]]);
  await expect.poll(async () => (await nodeAt(page, 'a'))[0]).toBeGreaterThan(a0[0] + 0.1);
  const a1 = await nodeAt(page, 'a');
  const b1 = await nodeAt(page, 'b');
  expect(b1[0] - b0[0]).toBeCloseTo(a1[0] - a0[0], 6);
  expect(await nodeAt(page, 'c')).toEqual([40, 30]);
  // The port badge on a goes along with the drag, not left where a stood.
  await expect.poll(async () => (await portBadgeAt(page, 'a'))[0]).toBeCloseTo(a1[0], 6);
  await undo.click();
  await expect.poll(async () => (await nodeAt(page, 'b'))[0]).toBeCloseTo(b0[0], 6);
  await expect.poll(async () => (await portBadgeAt(page, 'a'))[0]).toBeCloseTo(a0[0], 6);

  // Three presses of the up arrow are 3 cm, and one undo takes the burst back.
  for (let i = 0; i < 3; i += 1) await page.keyboard.press('ArrowUp');
  await expect.poll(async () => (await nodeAt(page, 'a'))[1]).toBeCloseTo(11.03, 6);
  await undo.click();
  await expect.poll(async () => (await nodeAt(page, 'a'))[1]).toBeCloseTo(11, 6);

  // Keys pressed in the open dialog stay in it: an arrow or Delete on its pivot buttons leaves the
  // picked nodes behind it where they are.
  await page.getByTestId('editor-dock-transform').click();
  const picked = page.getByRole('dialog');
  await picked.getByTestId('transform-angle').fill('90');
  await picked.getByTestId('transform-pivot-origin').focus();
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Delete');
  await page.keyboard.press('Escape');
  await expect(picked).toBeHidden();
  expect(await nodeAt(page, 'a')).toEqual(a0);
  await expect(page.getByText(/선택: 노드 2개/)).toBeVisible();

  // With nothing picked the dialog moves the whole layout: a quarter turn about the origin, then 1 m in x.
  await page.mouse.click(...(await worldToScreen(page, [30, 20])));
  await expect(page.getByText(/선택: 노드/)).toHaveCount(0);
  await page.getByTestId('editor-dock-transform').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('레이아웃 전체');
  await dialog.getByTestId('transform-dx').fill('1');
  await dialog.getByTestId('transform-angle').fill('90');
  await dialog.getByTestId('transform-pivot-origin').click();
  await dialog.getByRole('button', { name: '적용' }).click();
  await expect(dialog).toBeHidden();
  await expect.poll(async () => (await nodeAt(page, 'c'))[0]).toBeCloseTo(-29, 6);
  expect((await nodeAt(page, 'c'))[1]).toBeCloseTo(40, 6);

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();
  const saved = (await (await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth)).json()) as {
    data: { nodes: { id: string; position: { x: number; y: number; theta: number } }[] };
  };
  const c = saved.data.nodes.find((n) => n.id === 'c')!;
  expect(c.position).toEqual({ x: -29, y: 40, theta: 1.570796 });
});

/**
 * The layout's arrival radius is the default of every node without its own: set with nothing
 * picked, it becomes a new node's placeholder, undoes as one step and is saved at the overlay's
 * top level.
 */
test('layout editor - the layout arrival radius is set with nothing picked and saved', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'arrival-radius');

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  await page.getByTestId('editor-panel-tabs').getByRole('button', { name: '속성' }).click();

  const layoutRadius = page.getByTestId('layout-arrival-radius');
  await expect(page.getByTestId('layout-card')).toContainText('레이아웃');
  await expect(layoutRadius).toHaveValue('');
  await expect(layoutRadius).toHaveAttribute('placeholder', '기본 0.20 m');
  await layoutRadius.fill('0.35');
  await layoutRadius.press('Enter');
  await expect(layoutRadius).toHaveValue('0.35');
  await page.getByRole('button', { name: '되돌리기' }).click();
  await expect(layoutRadius).toHaveValue('');
  await page.getByRole('button', { name: '다시 실행' }).click();
  await expect(layoutRadius).toHaveValue('0.35');

  // A node with no radius of its own shows the layout's as its default.
  const box = (await canvas.boundingBox())!;
  await selectTool(page, '노드', '클릭으로 노드 배치, Esc 취소');
  await page.mouse.click(box.x + box.width * 0.4, box.y + box.height * 0.5);
  const nodeRadius = page.getByTestId('node-arrival-radius');
  await expect(nodeRadius).toHaveValue('');
  await expect(nodeRadius).toHaveAttribute('placeholder', '기본 0.35 m');

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();
  const saved = await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth);
  const doc = (await saved.json()) as { data: { node_arrival_radius?: number; nodes: { arrival_radius?: number }[] } };
  expect(doc.data.node_arrival_radius).toBe(0.35);
  expect(doc.data.nodes[0].arrival_radius).toBeUndefined();
});

/**
 * Positive control for the Modify probe: prove first that in write mode the same drag
 * really moves a vertex. Without it, the read-only check below would pass even when the
 * probe misses (broken hook, tolerance), which makes it vacuous.
 */
test('select tool Modify - dragging a vertex in write mode really changes the zone', async ({
  page,
  request,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'modify-probe', [
    {
      id: 'z1',
      name: '프로브 존',
      taxonomy: 'work',
      polygon: [
        [100, 100],
        [260, 100],
        [260, 220],
        [100, 220],
      ],
    },
  ]);

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  await expect(page.getByTestId('zones-layer-count')).toHaveText('1');
  await page.getByRole('button', { name: '선택', exact: true }).click();

  const before = await zoneRing(page);
  // Drag the top-right vertex; bottom-left can sit under the minimap in a narrow window (what is judged is "dragging changes the zone").
  await dragZoneVertex(page, [260, 220]);
  expect(await zoneRing(page)).not.toEqual(before);
});

/**
 * One edit card frame.
 *
 * The id input in the card header also rewrites references (link from and to), and a
 * duplicate id stays an error on that field without being applied. Link ends change through
 * combos. Ctrl + click on several items of one kind turns the header into "n selected";
 * "align top" lines up the y of three nodes and "enabled" is written to all three at once.
 * Everything is checked over the API after saving: the server document is the judge, not the editor state.
 */
test('layout editor - one edit card frame: id edit, link ends, multi-node align', async ({
  page,
  request,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'card-frame');

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  // Screen coordinates are re-measured on every click: clicking a right-panel element can make
  // Playwright scroll it into view and shift the canvas with it (observed 47 px). The canvas
  // size is unchanged, so a fractional position is still the same node.
  const at = async (fx: number, fy: number): Promise<[number, number]> => {
    const b = (await canvas.boundingBox())!;
    return [b.x + b.width * fx, b.y + b.height * fy];
  };
  const P1: [number, number] = [0.3, 0.3];
  const P2: [number, number] = [0.6, 0.45];
  const P3: [number, number] = [0.45, 0.65];
  const nodeCard = page.getByTestId('node-card');
  const idField = nodeCard.getByTestId('card-id');
  /** The node is selected right after placing; name it through the header id input (no re-click). */
  const rename = async (next: string) => {
    await expect(idField).toBeVisible();
    await idField.fill(next);
    await idField.press('Enter');
    await expect(idField).toHaveValue(next);
    // An id change rebuilds the feature; a hit test before the next frame reads the old index (observed).
    await page.waitForTimeout(400);
  };

  await selectTool(page, '노드', '클릭으로 노드 배치, Esc 취소');
  const nodeCount = page.getByTestId('nodes-layer-count');
  await page.mouse.click(...(await at(...P1)));
  await expect(nodeCount).toHaveText('1');
  await rename('gate-1');
  await page.mouse.click(...(await at(...P2)));
  await expect(nodeCount).toHaveText('2');
  const secondId = await idField.inputValue();
  await page.waitForTimeout(300);
  await page.mouse.click(...(await at(...P3)));
  await expect(nodeCount).toHaveText('3');
  await rename('dock-3');

  // Link P1 -> P2.
  await selectTool(page, '링크', '노드 → 노드 순서로 클릭해 연결, Esc 취소');
  await waitForNodeHitTestable(page, await at(...P1));
  await page.mouse.click(...(await at(...P1)));
  await page.waitForTimeout(400);
  await page.mouse.click(...(await at(...P2)));
  await expect(page.getByTestId('links-layer-count')).toHaveText('1');
  // The link card uses the same frame: id input and delete icon in the header, from and to as combos. Point the end at dock-3.
  const linkCard = page.getByTestId('link-card');
  await expect(linkCard.getByTestId('card-id')).toBeVisible();
  await expect(linkCard.getByRole('button', { name: '삭제' })).toBeVisible();
  await expect(linkCard.getByRole('combobox', { name: '시작 노드' })).toHaveValue('gate-1');
  await linkCard.getByRole('combobox', { name: '도착 노드' }).click();
  await page.getByRole('option', { name: 'dock-3' }).click();
  await expect(linkCard.getByRole('combobox', { name: '도착 노드' })).toHaveValue('dock-3');

  // Renaming the second node to "gate-1" shows the duplicate id error and the value stays.
  await selectTool(page, '선택');
  await page.waitForTimeout(400);
  await waitForNodeHitTestable(page, await at(...P2));
  await page.mouse.click(...(await at(...P2)));
  await expect(idField).toHaveValue(secondId);
  await idField.fill('gate-1');
  await idField.press('Enter');
  await expect(page.getByTestId('card-id-duplicate')).toBeVisible();
  await expect(idField).toHaveValue(secondId);

  // Ctrl + click selects all three nodes: header "3 selected", an align row, no id input.
  await page.keyboard.down('Control');
  await page.waitForTimeout(400);
  await page.mouse.click(...(await at(...P1)));
  await page.waitForTimeout(400);
  await page.mouse.click(...(await at(...P3)));
  await page.keyboard.up('Control');
  await expect(nodeCard.getByTestId('card-multi-count')).toHaveText('3개 선택');
  await expect(nodeCard.getByTestId('card-id')).toHaveCount(0);
  await expect(page.getByText(/선택: 노드 3개/)).toBeVisible();
  await nodeCard.getByRole('button', { name: '위 맞춤' }).click();
  // "Enabled" applies to all three: one switch.
  await nodeCard.getByRole('switch', { name: '사용' }).click();
  await expect(nodeCard.getByTestId('use-row')).toContainText('사용 안 함');

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();

  const saved = await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth);
  expect(saved.ok()).toBeTruthy();
  const doc = (await saved.json()) as {
    data: {
      nodes: { id: string; position: { x: number; y: number }; enabled?: boolean }[];
      links: { from: string; to: string }[];
    };
  };
  expect(doc.data.nodes.map((n) => n.id).sort()).toEqual(['dock-3', 'gate-1', secondId].sort());
  expect(doc.data.links).toEqual([expect.objectContaining({ from: 'gate-1', to: 'dock-3' })]);
  // Align top = max y (y points up on the site plane); all three share one y.
  const ys = doc.data.nodes.map((n) => n.position.y);
  expect(Math.max(...ys) - Math.min(...ys)).toBeLessThan(1e-6);
  expect(doc.data.nodes.every((n) => n.enabled === false)).toBe(true);
});

/**
 * A curved link (ADR-096) through the kernel the console loads as wasm: drawn along its curve, so a
 * click on the curve picks it where the straight chord lies far off; measured on its card; and
 * following a node moved by its position fields, so the save that checks its ends takes it.
 *
 * A quarter turn of radius 200 m from A (200, 100) heading +x to B (400, 300), centre (200, 300):
 * the curve's middle (341.4, 158.6) lies 58.6 m from the chord's (300, 200).
 */
test('layout editor - a curved link draws along its curve, shows its length and follows a moved node', async ({
  page,
  request,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'curve');
  const overlayRes = await request.put(`/api/v1/solutions/${seed.solutionId}/overlay`, {
    ...auth,
    data: {
      data: {
        nodes: [
          { id: 'A', position: { x: 200, y: 100, theta: 0 } },
          { id: 'B', position: { x: 400, y: 300, theta: 0 } },
        ],
        links: [
          {
            id: 'arc',
            from: 'A',
            to: 'B',
            trajectory: {
              degree: 2,
              knot_vector: [0, 0, 0, 1, 1, 1],
              control_points: [
                { x: 200, y: 100 },
                { x: 400, y: 100, weight: Math.SQRT1_2 },
                { x: 400, y: 300 },
              ],
            },
          },
        ],
      },
    },
  });
  expect(overlayRes.ok(), `overlay seed (${overlayRes.status()})`).toBeTruthy();

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  await selectTool(page, '선택');

  // On the curve: the link is picked and its card measures the curve.
  const middle = await worldToScreen(page, [200 + 200 * Math.SQRT1_2, 300 - 200 * Math.SQRT1_2]);
  await clickMapUntil(page, middle, () => page.getByTestId('link-card').isVisible());
  const linkCard = page.getByTestId('link-card');
  await expect(linkCard.getByTestId('link-curve-length')).toContainText('314.16 m');
  await expect(linkCard.getByTestId('link-curve-radius')).toContainText('200.00 m');

  // Move B up 50 m through its position field; the curve follows and the save takes it.
  const atB = await worldToScreen(page, [400, 300]);
  await waitForNodeHitTestable(page, atB);
  // Two clicks close together read as a double click, which selects nothing.
  await page.waitForTimeout(400);
  await page.mouse.click(...atB);
  await expect(page.getByText('선택: 노드 "B"')).toBeVisible();
  const posY = page.getByTestId('node-pos-y');
  await expect(posY).toBeVisible();
  await posY.fill('350000');
  await posY.press('Enter');

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();
  const saved = await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth);
  const doc = (await saved.json()) as {
    data: { links: { trajectory: { control_points: { x: number; y: number }[] } }[] };
  };
  const points = doc.data.links[0].trajectory.control_points;
  expect([points[0].x, points[0].y]).toEqual([200, 100]);
  expect([points[2].x, points[2].y]).toEqual([400, 350]);
});

/**
 * The first screen does not wait long for the curve kernel. The editor does: a node moved without it would
 * leave the curves of its links behind.
 */
test('layout editor - with the curve kernel late the console is drawn, and the editor opens once it is here', async ({ page }) => {
  let release = () => {};
  const released = new Promise<void>((resolve) => (release = resolve));
  await page.route(isKernelFile, async (route) => {
    await released;
    await route.continue().catch(() => undefined);
  });
  await page.goto('/fleet');
  await expect(page.getByRole('banner')).toBeVisible({ timeout: 6_000 });

  await page.goto('/solutions/00000000-0000-0000-0000-000000000000/layout');
  const failed = page.getByRole('alert').filter({ has: page.getByRole('button', { name: '다시 시도' }) });
  await expect(failed).toBeVisible();
  release();
  await page.getByRole('button', { name: '다시 시도' }).click();
  await expect(failed).toHaveCount(0);
});

/**
 * A curved link re-pointed to another node keeps its shape on its new ends, through the card's end
 * combo and through picking the node on the map, so the save that checks its ends takes it.
 * The quarter turn A (200, 100) → B (400, 300) goes to C (500, 300), then starts from D (250, 250).
 */
test('layout editor - a curved link re-pointed to another node follows it, by combo and by map pick', async ({
  page,
  request,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'curve-repoint');
  const at = (id: string, x: number, y: number) => ({ id, position: { x, y, theta: 0 } });
  const overlayRes = await request.put(`/api/v1/solutions/${seed.solutionId}/overlay`, {
    ...auth,
    data: {
      data: {
        nodes: [at('A', 200, 100), at('B', 400, 300), at('C', 500, 300), at('D', 250, 250)],
        links: [
          {
            id: 'arc',
            from: 'A',
            to: 'B',
            trajectory: {
              degree: 2,
              knot_vector: [0, 0, 0, 1, 1, 1],
              control_points: [
                { x: 200, y: 100 },
                { x: 400, y: 100, weight: Math.SQRT1_2 },
                { x: 400, y: 300 },
              ],
            },
          },
        ],
      },
    },
  });
  expect(overlayRes.ok(), `overlay seed (${overlayRes.status()})`).toBeTruthy();

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  await selectTool(page, '선택');

  const middle = await worldToScreen(page, [200 + 200 * Math.SQRT1_2, 300 - 200 * Math.SQRT1_2]);
  await clickMapUntil(page, middle, () => page.getByTestId('link-card').isVisible());
  const linkCard = page.getByTestId('link-card');
  await linkCard.getByRole('combobox', { name: '도착 노드' }).click();
  await page.getByRole('option', { name: 'C', exact: true }).click();
  await expect(linkCard.getByTestId('link-curve-invalid')).toHaveCount(0);

  const atD = await worldToScreen(page, [250, 250]);
  await waitForNodeHitTestable(page, atD);
  await linkCard.getByTestId('link-pick-from').click();
  await expect(linkCard.getByTestId('link-pick-from')).toHaveAttribute('aria-pressed', 'true');
  // Two clicks close together read as a double click, which selects nothing.
  await page.waitForTimeout(400);
  await page.mouse.click(...atD);
  await expect(linkCard.getByRole('combobox', { name: '시작 노드' })).toHaveValue('D');

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();
  const saved = await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth);
  const doc = (await saved.json()) as {
    data: { links: { from: string; to: string; trajectory: { control_points: { x: number; y: number }[] } }[] };
  };
  const arc = doc.data.links[0];
  expect([arc.from, arc.to]).toEqual(['D', 'C']);
  const points = arc.trajectory.control_points;
  expect([points[0].x, points[0].y]).toEqual([250, 250]);
  expect([points.at(-1)!.x, points.at(-1)!.y]).toEqual([500, 300]);
});

/**
 * A free curve (ADR-096 D2): a straight two-way link made a curve from its card, then bent by
 * dragging a control point on the map. The card measures the bend, the reverse link takes the same
 * shape the other way, and the save takes both. A (150, 300) → B (350, 300); the first inner control
 * point goes from (216.7, 300) to (216.7, 360). Move lock stays on: bending a selected curve is a
 * shape edit, like moving a zone's vertex.
 */
test('layout editor - a free curve is bent by dragging a control point, both ways', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'curve-free');
  const at = (id: string, x: number, y: number) => ({ id, position: { x, y, theta: 0 } });
  const overlayRes = await request.put(`/api/v1/solutions/${seed.solutionId}/overlay`, {
    ...auth,
    data: {
      data: {
        nodes: [at('A', 150, 300), at('B', 350, 300), at('C', 250, 450)],
        links: [
          { id: 'AB', from: 'A', to: 'B' },
          { id: 'BA', from: 'B', to: 'A' },
        ],
      },
    },
  });
  expect(overlayRes.ok(), `overlay seed (${overlayRes.status()})`).toBeTruthy();

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  await selectTool(page, '선택');

  // The two lanes are drawn 5 px either side of the centre line; the click lands on the lower one, A → B.
  const onLink = await worldToScreen(page, [300, 300]);
  await clickMapUntil(page, [onLink[0], onLink[1] + 5], () => page.getByText('선택: 링크 "A → B"').isVisible());
  const linkCard = page.getByTestId('link-card');
  await linkCard.getByTestId('link-free').click();
  await expect(linkCard.getByTestId('link-curve-radius')).toContainText('굽지 않음');

  const handle = await worldToScreen(page, [150 + 200 / 3, 300]);
  const target = await worldToScreen(page, [150 + 200 / 3, 360]);
  await page.waitForTimeout(400);
  await page.mouse.move(...handle);
  await page.mouse.down();
  await page.mouse.move(target[0], target[1], { steps: 12 });
  await page.mouse.up();
  await expect(linkCard.getByTestId('link-curve-radius')).not.toContainText('굽지 않음');
  await expect(page.getByText('선택: 링크 "A → B"')).toBeVisible();

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();
  const saved = await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth);
  const doc = (await saved.json()) as {
    data: { links: { id: string; trajectory?: { control_points: { x: number; y: number }[] } }[] };
  };
  const there = doc.data.links.find((l) => l.id === 'AB')!.trajectory!.control_points;
  const back = doc.data.links.find((l) => l.id === 'BA')!.trajectory!.control_points;
  expect(there[1].y).toBeGreaterThan(350);
  expect(back.map((c) => [c.x, c.y])).toEqual([...there].reverse().map((c) => [c.x, c.y]));
});

/**
 * The curve tools on a real layout (ADR-096): a two-way right-angle corner at C rounded with a
 * radius and a transition, and a lane change Q → R curved into an S along the lanes at its ends.
 * The save takes both, so the kernel the editor drew with agrees with the server's check.
 *
 * Corner: A (100, 100) → C (200, 100) → B (200, 200), both ways. Lanes: P (100, 300) → Q (150, 300)
 * along +x, R (250, 320) → S (300, 320) along +x, and Q → R between them.
 */
test('layout editor - a corner is rounded and a lane change becomes an S, and the save takes both', async ({
  page,
  request,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'curve-tools');
  const at = (id: string, x: number, y: number) => ({ id, position: { x, y, theta: 0 } });
  const overlayRes = await request.put(`/api/v1/solutions/${seed.solutionId}/overlay`, {
    ...auth,
    data: {
      data: {
        nodes: [at('A', 100, 100), at('C', 200, 100), at('B', 200, 200), at('P', 100, 300), at('Q', 150, 300), at('R', 250, 320), at('S', 300, 320)],
        links: [
          { id: 'AC', from: 'A', to: 'C' },
          { id: 'CB', from: 'C', to: 'B' },
          { id: 'BC', from: 'B', to: 'C' },
          { id: 'CA', from: 'C', to: 'A' },
          { id: 'PQ', from: 'P', to: 'Q' },
          { id: 'QR', from: 'Q', to: 'R' },
          { id: 'RS', from: 'R', to: 'S' },
        ],
      },
    },
  });
  expect(overlayRes.ok(), `overlay seed (${overlayRes.status()})`).toBeTruthy();

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  await selectTool(page, '선택');

  // Round the corner at C: radius 20 m with 5 m transitions; the new curve is selected and measured.
  const atC = await worldToScreen(page, [200, 100]);
  await waitForNodeHitTestable(page, atC);
  await page.mouse.click(...atC);
  await expect(page.getByText('선택: 노드 "C"')).toBeVisible();
  await page.getByTestId('node-round-corner').click();
  const dialog = page.getByTestId('round-corner-dialog');
  await dialog.getByTestId('round-corner-radius').fill('20');
  await dialog.getByTestId('round-corner-radius').press('Enter');
  await dialog.getByTestId('round-corner-transition').fill('5');
  await dialog.getByTestId('round-corner-transition').press('Enter');
  await dialog.getByTestId('round-corner-apply').click();
  await expect(dialog).toBeHidden();
  const linkCard = page.getByTestId('link-card');
  await expect(linkCard.getByTestId('link-curve-radius')).toContainText('20.00 m');

  // Curve the lane change Q → R from its card.
  const onQR = await worldToScreen(page, [200, 310]);
  await page.waitForTimeout(400);
  await clickMapUntil(page, onQR, () => page.getByText('선택: 링크 "Q → R"').isVisible());
  await expect(linkCard.getByTestId('link-join')).toBeEnabled();
  await linkCard.getByTestId('link-join').click();
  await expect(linkCard.getByTestId('link-curve-length')).toBeVisible();

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();
  const saved = await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth);
  const doc = (await saved.json()) as {
    data: { nodes: { id: string }[]; links: { id: string; from: string; to: string; trajectory?: unknown }[] };
  };
  expect(doc.data.nodes.some((n) => n.id === 'C')).toBe(false);
  const curved = doc.data.links.filter((l) => l.trajectory).map((l) => l.id);
  expect(curved).toHaveLength(3);
  expect(curved).toContain('QR');
});

/**
 * RBAC read-only: entering the editor with the two roles lacking `solution:write`
 * (Operator, Manager) allows viewing but locks the whole editing surface. Manager has the
 * operate tier (start/stop) but no definition writes, so the editor must lock it like
 * Operator. A draft solution is used, so this is the pure permission path, separate from
 * the lifecycle lock.
 *
 * Inheriting the admin storageState would skip the permission path, so this block starts
 * with an empty session and logs in through the UI as each role.
 */
test.describe('layout editor - RBAC read-only', () => {
  test.use({ storageState: { cookies: [], origins: [] } });

  const pendingUsers: string[] = [];

  // User delete is a soft delete, so the public path never removes the row and each run
  // would leave an `e2e-rbac-op-*` behind. The id is already known, so force-delete directly
  // without a name lookup.
  test.afterEach(async ({ request }) => {
    if (pendingUsers.length === 0) return;
    const token = await apiToken(request);
    const auth = { headers: { authorization: `Bearer ${token}` } };
    while (pendingUsers.length > 0) {
      const id = pendingUsers.pop()!;
      const res = await request.delete(forceDeletePath('users', id), auth);
      expect(res.ok(), `teardown user (${res.status()})`).toBeTruthy();
    }
  });

  for (const seat of [
    // An `e2e-` prefix per suite avoids clashing with reserved usernames (operator and so on).
    { role: 'Operator', label: 'rbac', username: 'e2e-rbac-op', password: 'e2e-rbac-op-pw-1' },
    // Manager has the operate tier, yet the editor is still locked.
    { role: 'Manager', label: 'rbac-mgr', username: 'e2e-rbac-mgr', password: 'e2e-rbac-mgr-pw-1' },
  ] as const) {
    test(`${seat.role} can only view - tools locked + canvas Modify inactive + server 403`, async ({
      page,
      request,
    }) => {
      const adminToken = await apiToken(request);
      const adminAuth = { headers: { authorization: `Bearer ${adminToken}` } };
      const seed = await seedSolution(request, adminAuth, seat.label, [
        {
          id: 'z1',
          name: '픽존 A',
          taxonomy: 'work',
          polygon: [
            [100, 100],
            [260, 100],
            [260, 220],
            [100, 220],
          ],
        },
      ]);

      const userRes = await request.post('/api/v1/users', {
        ...adminAuth,
        data: { username: seat.username, password: seat.password, role: seat.role },
      });
      expect(userRes.ok(), `${seat.role} seed (${userRes.status()})`).toBeTruthy();
      pendingUsers.push(((await userRes.json()) as { id: string }).id);

      await page.goto('/login');
      await page.getByLabel('아이디').fill(seat.username);
      await page.getByLabel('비밀번호', { exact: true }).fill(seat.password);
      await page.getByRole('button', { name: '로그인', exact: true }).click();
      await page.waitForURL('**/fleet');

      await page.goto(`/solutions/${seed.solutionId}/layout`);
      const canvas = page.getByTestId('layout-canvas');
      await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();

      // Viewing works: the seeded zone shows in the layer panel.
      await expect(page.getByTestId('zones-layer-count')).toHaveText('1');

      // Header: the permission lock caption appears in one place (header band), and save/undo/redo are not rendered.
      await expect(page.getByTestId('layout-editor-locked')).toHaveText('편집 권한이 없습니다');
      await expect(page.getByRole('button', { name: '저장', exact: true })).toHaveCount(0);

      // Tool dock: only view tools (select, measure); without permission the editing tools are not shown.
      await expect(page.getByRole('button', { name: '선택', exact: true })).toBeEnabled();
      await expect(page.getByRole('button', { name: '측정', exact: true })).toBeEnabled();
      for (const tool of ['영역 그리기', '노드', '링크', '포트', '설비', '삭제']) {
        await expect(page.getByRole('button', { name: tool, exact: true })).toHaveCount(0);
      }

      // No property panel until something is picked; then it floats over the map and closes.
      const panel = page.getByTestId('editor-panel');
      await expect(panel).toHaveCount(0);
      const [zx, zy] = await worldToScreen(page, [180, 160]);
      await page.mouse.click(zx, zy);
      await expect(panel).toBeVisible();
      await expect(panel.getByRole('heading', { name: '속성' })).toBeVisible();
      await panel.getByRole('button', { name: '닫기' }).click();
      await expect(panel).toHaveCount(0);

      // The canvas is locked too, apart from the tool buttons: if Modify were attached to the live
      // select tool, a vertex drag would change the document. The Modify probe test above shows
      // the same drag does change the zone in write mode.
      const before = await zoneRing(page);
      expect(before).toHaveLength(5); // closed ring = 4 vertices + closing point
      await dragZoneVertex(page, [100, 100]);
      expect(await zoneRing(page)).toEqual(before);

      // The server enforces the same boundary: an overlay write with this role's token is 403.
      const roleLogin = await request.post('/api/v1/auth/login', {
        data: { username: seat.username, password: seat.password },
      });
      expect(roleLogin.ok(), `${seat.role} API login (${roleLogin.status()})`).toBeTruthy();
      const roleToken = ((await roleLogin.json()) as { access_token: string }).access_token;
      const denied = await request.put(`/api/v1/solutions/${seed.solutionId}/overlay`, {
        headers: { authorization: `Bearer ${roleToken}` },
        data: { data: { zones: [] } },
      });
      expect(denied.status()).toBe(403);
    });
  }
});

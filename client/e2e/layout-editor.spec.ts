/**
 * 레이아웃 편집기 E2E (TASK-059A).
 *
 * 커버 흐름: 배경+월드팩+솔루션 시드 → 편집기 진입 → OpenLayers 캔버스 렌더 →
 * 존 그리기 → 속성 편집 → 저장 → **API 로 서버 반영 확인** → Undo/Redo.
 *
 * 배경 타일 피라미드는 아직 없어 캔버스 바닥은 플레이스홀더 벡터다 — 검증
 * 대상은 "OL 이 m 좌표계 위에서 오버레이를 그리고 편집한다"까지.
 */
import { expect, test } from '@playwright/test';
import type { APIRequestContext, Page } from '@playwright/test';

import { apiToken, selectTool, waitForNodeHitTestable } from './helpers';
import { forceDeletePath } from './fixtures';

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
 * 영역 그리기 도구로 전환하고 **실제로 붙을 때까지** 기다린다. 도구를 누른 직후
 * 바로 클릭하면 그 클릭이 OL Draw 부착 전에 떨어져 정점 하나가 통째로 사라진다
 * (실측). 힌트 문구 전환이 부착 완료 신호다.
 */
async function selectZoneTool(page: Page): Promise<void> {
  await page.getByRole('button', { name: '영역 그리기' }).click();
  await expect(page.getByText('클릭으로 점 추가, 더블클릭으로 완성, Esc 취소')).toBeVisible();
}

/**
 * 폴리곤 그리기. 클릭 사이에 간격을 둔다 — 간격 없이 연속 클릭하면 브라우저가
 * 더블클릭으로 합쳐 OL Draw 가 정점을 다 받기 전에 종료된다(실측).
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
 * DEV 전용 캔버스 테스트 훅(`__probeLayoutTest`, LayoutCanvas) 접근자.
 *
 * 캔버스 Modify 검증(#105 이월)은 월드→화면 변환 없이는 꼭짓점을 겨냥할 수
 * 없다 — OL Modify 의 그립 허용 오차가 10px 이라 "대충 그 근처" 클릭으로는
 * 프로브가 공허해진다(빗나가면 아무 일도 안 일어나는 것이 정상이므로).
 */
interface LayoutTestHook {
  map: { getPixelFromCoordinate(coordinate: number[]): number[] | null };
  zones: {
    getFeatures(): { getGeometry(): { getCoordinates(): number[][][] } }[];
  };
}

/** 월드 좌표의 화면(page) 좌표 — OL 픽셀은 뷰포트 기준이라 offset 을 더한다. */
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

/** 첫 영역의 외곽 링 좌표(월드 m) — Modify 프로브의 전후 비교 대상. */
async function zoneRing(page: Page): Promise<number[][]> {
  return page.evaluate(
    () =>
      (window as unknown as { __probeLayoutTest?: LayoutTestHook }).__probeLayoutTest!.zones
        .getFeatures()[0]!
        .getGeometry()
        .getCoordinates()[0],
  );
}

/** 영역 꼭짓점을 겨냥해 드래그한다 — Modify 가 붙어 있으면 기하가 바뀐다. */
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
  // 이름이 고정되었으므로(#115, 이월 A9) 이전 실행이 죽으며 남긴 동명 행을 먼저
  // 치운다. afterEach 는 테스트가 실패해도 돌지만 프로세스가 죽으면 못 돈다 —
  // 이름에 타임스탬프를 붙이던 이유가 그것이었고, 여기서 그 이유를 없앤다.
  await reclaimByName(request, auth, solutionName, mapName);
  const mapRes = await request.post('/api/v1/maps', { ...auth, data: { name: mapName } });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const map = (await mapRes.json()) as { id: string };

  // 맵이 생기는 즉시 등록하고 이후 단계는 같은 객체를 채운다 — 중간 단계의
  // expect 실패도 afterEach 정리를 빠져나가지 못한다(#105 리뷰: 부분 시드
  // 잔여물 창 폐쇄).
  const seed: Seed = { solutionId: '', mapId: map.id, mapName, solutionName };
  pendingSeeds.push(seed);

  // 월드팩은 승격 산출물이라 시드가 만들지 않는다(ADR-067) — 편집기는 초안에서 논다.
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
 * 이전 실행이 남긴 동명 행을 강제 삭제한다 (#115, 이월 A9).
 *
 * 소유 순서가 강제한다 — 솔루션이 배경을 핀하고 있으므로 솔루션을 먼저 지워야
 * 배경 삭제가 409 로 막히지 않는다. 목록 필터는 `ILIKE '%v%'` 라 **정확 일치
 * 재필터가 필수**다(#111 SW 버전 계열에서 만난 함정).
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
 * 테스트 본문이 아니라 afterEach 에서 정리한다(#102 Sage) — 본문 중간의
 * expect 실패로 빨간 런이 되어도 시드가 누적되지 않는다. 같은 파일의
 * 테스트는 같은 워커에서 순차 실행되므로 모듈 상태로 충분하다.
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
 * 시드 역순 정리 — 솔루션을 먼저 지워 월드팩 핀을 풀고, 맵을 지우면 월드팩은
 * ON DELETE CASCADE(0022)로 함께 사라진다. 잔여 시드가 실행마다 쌓이던 이월
 * 건 해소(#102 A7).
 */
async function teardownSeed(
  request: APIRequestContext,
  auth: { headers: Record<string, string> },
  seed: Seed,
): Promise<void> {
  // 삭제 실패는 단언으로 드러낸다 — 침묵하면 A7 이 고친 잔여 누적이
  // 관측 불가능하게 재발한다(#102 Sage). 시드와 대칭(expect.ok).
  // solutionId 가 비어 있으면 시드가 솔루션 생성 전에 실패한 것 — 맵만 지운다.
  if (seed.solutionId) {
    const sol = await request.delete(`/api/v1/solutions/${seed.solutionId}`, auth);
    expect(sol.ok(), `teardown solution (${sol.status()})`).toBeTruthy();
  }
  const map = await request.delete(`/api/v1/maps/${seed.mapId}`, auth);
  expect(map.ok(), `teardown map (${map.status()})`).toBeTruthy();
}

test('레이아웃 편집기 — OL 캔버스 렌더 + 배경 핀 + 상태바', async ({ page, request }) => {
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

  // OpenLayers 가 실제로 마운트됐는지 — 뷰포트 + 캔버스 엘리먼트.
  const canvasHost = page.getByTestId('layout-canvas');
  await expect(canvasHost).toBeVisible();
  await expect(canvasHost.locator('.ol-viewport canvas').first()).toBeVisible();

  // 헤더: 솔루션 이름 + 배경 핀 + 배경은 읽기 전용이라는 표시.
  await expect(page.getByText(seed.solutionName)).toBeVisible();
  await expect(page.getByTestId('background-pin')).toContainText(`배경 ${seed.mapName}`);
  await expect(page.getByText('읽기 전용')).toBeVisible();
  // 방법 설명은 본문이 아니라 「?」 안내에 있다(규칙 3).
  await expect(page.getByRole('button', { name: '페이지 안내' })).toBeVisible();

  // 레이어 패널이 시드한 영역 개수를 읽는다.
  await expect(page.getByTestId('zones-layer-count')).toHaveText('2');

  // 상태바: 초기 선택 없음 + 포인터 이동 시 m 좌표가 갱신된다.
  await expect(page.getByText('선택: 없음')).toBeVisible();
  const box = (await canvasHost.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await expect(page.getByText(/x: [\d.]+, y: [\d.]+ \(m\)/)).toBeVisible();

  // 미니맵 접기 토글 (이월 A6). 미니맵은 좌하단 고정이라 그 자리의 대상과
  // 겹치므로 사용자가 치울 수 있어야 하고, **그 선택이 새로고침을 넘겨야** 한다
  // — 안 그러면 볼 때마다 다시 접어야 한다.
  const minimap = canvasHost.locator('.ol-overviewmap');
  await expect(minimap).toBeVisible();
  const collapse = page.getByRole('button', { name: '미니맵 접기' });
  await expect(collapse).toHaveAttribute('aria-expanded', 'true');
  // 펼침 상태의 미니맵은 실제로 자리를 차지한다(버튼만 남은 상태와 구분).
  expect((await minimap.boundingBox())!.width).toBeGreaterThan(100);

  await collapse.click();
  const expand = page.getByRole('button', { name: '미니맵 펼치기' });
  await expect(expand).toHaveAttribute('aria-expanded', 'false');
  expect((await minimap.boundingBox())!.width).toBeLessThan(60);

  await page.reload();
  await expect(canvasHost.locator('.ol-viewport canvas').first()).toBeVisible();
  // 접힘은 localStorage 에 남지만 테스트마다 컨텍스트가 `storageState` 로 새로
  // 만들어지므로 뒤 테스트로 새지 않는다 — 되돌려 놓지 않는다.
  await expect(page.getByRole('button', { name: '미니맵 펼치기' })).toBeVisible();
});

test('레이아웃 편집기 — 영역 그리기 → 속성 편집 → 저장 → 서버 반영', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'draw');

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  const box = (await canvas.boundingBox())!;

  // 영역 그리기 도구 → 폴리곤 3점 + 더블클릭 완성.
  await selectZoneTool(page);
  await drawPolygon(page, [
    [box.x + box.width * 0.25, box.y + box.height * 0.25],
    [box.x + box.width * 0.6, box.y + box.height * 0.25],
    [box.x + box.width * 0.6, box.y + box.height * 0.45],
  ]);

  // 그리기가 끝나면 새 영역이 선택되고 속성 패널이 채워진다.
  const nameField = page.getByLabel('이름');
  await expect(nameField).toHaveValue('새 영역');
  await expect(page.getByText(/선택: 영역 "새 영역"/)).toBeVisible();
  await expect(page.getByText('변경사항 있음')).toBeVisible();

  // 속성 편집 — 이름과 분류.
  await nameField.fill('픽존 A');
  await page.getByRole('combobox', { name: '분류' }).click();
  await page.getByRole('option', { name: '충전 영역' }).click();

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();

  // 서버에 실제로 남았는지 — 편집기 상태가 아니라 API 로 확인한다.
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

test('레이아웃 편집기 — Undo/Redo 가 그리기를 되돌린다', async ({ page, request }) => {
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
  // 캔버스 크기에 대한 비율로 — 고정 픽셀은 폭이 좁은 실행에서 바깥에 떨어진다.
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


test('레이아웃 편집기 — 저장하지 않은 변경은 나가기 전에 묻는다 · 「닫기」는 솔루션으로', async ({
  page,
  request,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'leave');

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();

  // 새 노드 ID 는 종류 접두 + 일련번호다(R26) — 상태줄이 그 이름을 읽는다.
  const box = (await canvas.boundingBox())!;
  await selectTool(page, '노드', '클릭으로 노드 배치, Esc 취소');
  await page.mouse.click(box.x + box.width * 0.4, box.y + box.height * 0.5);
  await expect(page.getByTestId('nodes-layer-count')).toHaveText('1');
  await expect(page.getByText('선택: 노드 "N-001"')).toBeVisible();

  // 메뉴로 나가려 하면 묻는다 — 취소하면 그대로 남는다.
  await page.getByRole('link', { name: '관제', exact: true }).first().click();
  await expect(page.getByText('저장하지 않은 변경이 있습니다 — 나가면 사라집니다')).toBeVisible();
  await page.getByRole('button', { name: '취소' }).click();
  await expect(page).toHaveURL(new RegExp(`/solutions/${seed.solutionId}/layout$`));

  // 「닫기」도 같은 확인을 거쳐 솔루션 상세로 돌아간다.
  await page.getByTestId('layout-editor-close').click();
  await page.getByTestId('layout-editor-discard').click();
  await expect(page).toHaveURL(new RegExp(`/solutions/${seed.solutionId}$`));
});

test('레이아웃 편집기 — 노드 배치 → 링크 연결 → 저장 → 서버 반영 (TASK-059B)', async ({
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

  // 노드 2개 배치 — 도구는 유지되므로 연속 클릭으로 놓는다.
  await selectTool(page, '노드', '클릭으로 노드 배치, Esc 취소');
  const nodeCount = page.getByTestId('nodes-layer-count');
  await page.mouse.click(...p1);
  await expect(nodeCount).toHaveText('1');
  await page.mouse.click(...p2);
  await expect(nodeCount).toHaveText('2');

  // 링크 연결 — singleclick 은 더블클릭 판별 대기가 있어 클릭 간격을 둔다.
  await selectTool(page, '링크', '노드 → 노드 순서로 클릭해 연결, Esc 취소');
  const linkCount = page.getByTestId('links-layer-count');
  await page.mouse.click(...p1);
  await page.waitForTimeout(400);
  await page.mouse.click(...p2);
  await expect(linkCount).toHaveText('1');

  // 새 링크가 선택되어 속성 카드가 선다 — 링크는 한 방향이라 방향 칸이 없다(ADR-072).
  await expect(page.getByLabel('제한 속도')).toBeVisible();
  await expect(page.getByLabel('방향')).toHaveCount(0);

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();

  // 서버에 실제로 남았는지 — 편집기 상태가 아니라 API 로 확인한다.
  const saved = await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth);
  expect(saved.ok()).toBeTruthy();
  const doc = (await saved.json()) as {
    data: {
      nodes: { id: string; position: { x: number; y: number } }[];
      links: { from: string; to: string }[];
    };
  };
  expect(doc.data.nodes).toHaveLength(2);
  expect(doc.data.links).toHaveLength(1);
  // 링크는 한 방향이다(ADR-072) — 옛 `direction` 칸은 쓰지 않는다.
  expect(doc.data.links[0]).not.toHaveProperty('direction');
  const nodeIds = doc.data.nodes.map((n) => n.id);
  expect(nodeIds).toContain(doc.data.links[0].from);
  expect(nodeIds).toContain(doc.data.links[0].to);

  // 노드를 선택해 지우면 딸린 링크가 함께 사라지고(batch 명령), undo 한 번에
  // 둘 다 복원된다 — 사용자 1동작 = 이력 1건. p1 은 방금 노드를 놓은 화면
  // 좌표라 재클릭이 확실히 맞는다.
  await selectTool(page, '선택', '위 오버레이 편집');
  await page.mouse.click(...p1);
  await expect(page.getByText(/선택: 노드/)).toBeVisible();
  await page.getByTestId('node-card').getByRole('button', { name: '삭제' }).click();
  await expect(nodeCount).toHaveText('1');
  await expect(linkCount).toHaveText('0');

  await page.getByRole('button', { name: '되돌리기' }).click();
  await expect(nodeCount).toHaveText('2');
  await expect(linkCount).toHaveText('1');

});

test('레이아웃 편집기 — 포트·설비 배치 → 저장 → 서버 반영', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'place');

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  const box = (await canvas.boundingBox())!;

  // 포트는 좌표가 아니라 **접점 노드**에 붙는다 — 먼저 노드를 하나 놓는다.
  const nodeAt: [number, number] = [box.x + box.width * 0.2, box.y + box.height * 0.7];
  await selectTool(page, '노드', '클릭으로 노드 배치, Esc 취소');
  await page.mouse.click(...nodeAt);
  await expect(page.getByTestId('nodes-layer-count')).toHaveText('1');
  await waitForNodeHitTestable(page, nodeAt);

  // 설비 = 기준정보 개체를 **골라 놓는다**(ADR-062, 편집기는 개체를 만들지 않는다).
  // 이 spec 이 개체 하나를 등록해 두고 끝에 지운다. 포트보다 먼저 놓는다 — 포트의
  // 소유 설비 후보가 되어야 하기 때문이다(시안 #179: 흐름은 설비 먼저).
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

  // 배치 칸 = 편집기를 열 때의 첫 칸이다. 노드를 놓으며 오버레이 칸으로 넘어갔으므로
  // 되돌아간다(TASK-178 S2). 순서는 **고르고 → 도면을 누른다**(C 판단 A).
  await page.getByTestId('editor-panel-tabs').getByRole('button', { name: '배치' }).click();
  const picker = page.getByTestId('equipment-picker');
  await expect(picker).toBeVisible();
  const unitRow = page.getByTestId('equipment-picker-row').filter({ hasText: unitName });
  await expect(unitRow.getByText('미배치')).toBeVisible();
  // 고르기 전에는 사유 줄이 없다 — 방법 설명은 「?」 안내에 있다(규칙 3 · 4).
  await expect(page.getByTestId('equipment-picker-status')).toHaveCount(0);
  await unitRow.click();
  await expect(page.getByTestId('equipment-picker-status')).toContainText(unitName);
  await expect(page.getByText('도면을 눌러 고른 개체를 놓습니다, Esc 취소')).toBeVisible();
  await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.7);
  await expect(page.getByTestId('equipments-layer-count')).toHaveText('1');
  // 배치가 선택되고 카드는 개체 정보를 읽기 전용으로 든다 — 이름·타입 편집 칸은 없다(설명 문장도 없다 · P2).
  await expect(page.getByTestId('equipment-card')).toContainText(unitName);
  await expect(page.getByLabel('설비 타입')).toHaveCount(0);

  // 같은 노드를 두 번 누르면 다단 랙처럼 두 단이 쌓인다(Master #132).
  // 한 단씩 확인한다 — 합계만 보면 어느 클릭이 안 먹었는지 알 수 없다.
  // 설비를 놓은 맵 클릭이 250ms 안에 뒤따르는 클릭을 더블클릭으로 접는다(OL
  // `singleclick` 에뮬레이션) — 사람은 못 내는 속도지만 테스트는 낸다(#183 실측:
  // 배치 클릭 → 패널 행 클릭 → 도구 전환 → 노드 클릭이 200ms 안에 끝났다).
  await page.waitForTimeout(300);
  await selectTool(page, '포트', '노드를 클릭해 포트 추가, Esc 취소');
  const portCount = page.getByTestId('ports-layer-count');
  await waitForNodeHitTestable(page, nodeAt);
  await page.mouse.click(...nodeAt);
  await expect(portCount).toHaveText('1');

  // 포트 소유(ADR-060 Slice 2) — 방금 만든 1단 포트가 선택돼 있다. 정하기 전엔
  // 패널이 "작업양식이 가리킬 수 없다"고 말하고, 소유 설비를 방금 놓은 배치로 정한다.
  // 문제가 있을 때만 머리 아래 한 줄(디자인 4차 M16) — 사유 문장은 툴팁이 든다.
  const ownerMissing = page.getByTestId('port-card').getByText('소유 설비 없음');
  await expect(ownerMissing).toBeVisible();
  await page.getByRole('combobox', { name: '소유 설비' }).click();
  await page.getByRole('option', { name: `${unitName} · 포트 0개` }).click();
  await expect(ownerMissing).toHaveCount(0);

  // 같은 좌표를 잇달아 누르므로 브라우저의 더블클릭 판정을 확실히 벗어나야 한다
  // — OL `singleclick` 은 더블클릭이 뒤따르면 아예 발화하지 않는다.
  await page.waitForTimeout(700);
  await page.mouse.click(...nodeAt);
  await expect(portCount).toHaveText('2');

  // 「사용」은 배치가 덮는 값이다(ADR-066 Amendment 3 결정 16·17) — 방금 만든 2단 포트를
  // 여기서 끄면 그 사실이 오버레이에 실려야 한다.
  await page.getByRole('switch', { name: '사용' }).click();

  // 음성 대조 — 노드가 없는 빈 곳을 눌러도 포트는 늘지 않는다. 좌표만 있는
  // 포트를 만들면 라우터가 닿을 수 없는 목적지가 생기기 때문이다.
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
  // 두 포트가 **같은 노드**를 가리키고 단이 1·2 로 쌓였다.
  const nodeId = doc.data.nodes[0].id;
  expect(doc.data.ports.every((p) => p.node_id === nodeId)).toBeTruthy();
  expect(doc.data.ports.map((p) => p.level).sort()).toEqual([1, 2]);
  // 1단 포트만 소유를 가진다 — 소유는 배치 id 를 가리키고, 2단은 물리만 있는 포트로 남는다.
  const byLevel = Object.fromEntries(doc.data.ports.map((p) => [p.level, p]));
  expect(byLevel[1].equip_id).toBe(doc.data.equipments[0].id);
  expect(byLevel[2].equip_id).toBeUndefined();
  // 끈 포트만 값을 든다 — 켜진 포트는 오버라이드 없이 개체 · 캐노니컬 기본을 따른다.
  expect(byLevel[2].enabled).toBe(false);
  expect(byLevel[1].enabled).toBeUndefined();
  expect(doc.data.equipments).toHaveLength(1);
  // 저장된 배치는 개체를 가리키고, GET 이 이름·종류를 개체에서 채워 준다.
  expect(doc.data.equipments[0].equipment_id).toBe(unitId);
  expect(doc.data.equipments[0].label).toBe(unitName);
  expect(doc.data.equipments[0].equipment_type).toBe('Charger');

  // 놓인 개체는 지울 수 없다(409) — 도면에서 빼야 지워진다. 솔루션 teardown 은
  // afterEach 가 하므로, 여기서는 배치를 걷어 낸 뒤 개체를 정상 경로로 지운다.
  const blocked = await request.delete(`/api/v1/equipments/${unitId}`, auth);
  expect(blocked.status()).toBe(409);
  const unplaced = await request.put(`/api/v1/solutions/${seed.solutionId}/overlay`, {
    ...auth,
    // 배치를 걷으면 그 배치를 소유로 든 포트도 풀어야 한다 — 서버가 매달린
    // 소유(`equip_id`)를 저장 시점에 거부한다(ADR-060 Slice 2).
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
 * 디자인 4차 M2 · Master #201 「편집기 저장 때 함께」 — 편집기에서 고친 개체 포트의 오프셋은
 * 편집기 「저장」 한 번에 설비 개체로 간다. 오버레이 저장은 개체 파생 키를 벗기므로, 이 흐름이
 * 없으면 값이 조용히 사라진다. 놓자마자 고치는 경우(기준선에 없는 포트)를 일부러 지난다.
 */
test('레이아웃 편집기 — 개체 포트 오프셋을 고치면 저장이 개체에 쓴다 (M2)', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'unit-offset');

  // 포트 하나(A1)를 선언한 타입과 그 개체.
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

    // 배치 칸(편집기의 첫 칸)에서 개체를 고르고 도면을 눌러 놓는다 — 포트가 따라온다.
    await expect(page.getByTestId('equipment-picker')).toBeVisible();
    await page.getByTestId('equipment-picker-row').filter({ hasText: unitName }).click();
    await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.5);
    await expect(page.getByTestId('equipments-layer-count')).toHaveText('1');
    await expect(page.getByTestId('ports-layer-count')).toHaveText('1');

    // 설비 카드의 포트 표시에서 A1 을 고르면 포트 카드가 선다 — 오프셋은 여기서도 고친다.
    await page.getByTestId('equipment-unit-ports').getByRole('button', { name: 'A1' }).click();
    await expect(page.getByTestId('port-unit-card')).toContainText('A1');
    await page.getByLabel('오프셋 X').fill('120');
    await page.getByLabel('오프셋 Y').fill('0');
    await page.getByLabel('오프셋 Z').fill('900');

    await page.getByRole('button', { name: '저장', exact: true }).click();
    await expect(page.getByText('저장됨', { exact: true })).toBeVisible();
    const unit = (await (await request.get(`/api/v1/equipments/${unitId}`, auth)).json()) as {
      ports: { id: string; offset?: { x: number; y: number; z: number } }[];
    };
    expect(unit.ports[0]).toMatchObject({ id: 'A1', offset: { x: 120, y: 0, z: 900 } });
  } finally {
    // 놓인 개체는 지워지지 않는다 — 배치를 걷고 개체 · 타입 순서로 지운다.
    await request.put(`/api/v1/solutions/${seed.solutionId}/overlay`, {
      ...auth,
      data: { data: { zones: [], nodes: [], links: [], ports: [], equipments: [] } },
    });
    await request.delete(`/api/v1/equipments/${unitId}`, auth);
    await request.delete(`/api/v1/equipment-types/${typeId}`, auth);
  }
});

/** 화면 두 점 사이를 끈다 — 점 피처의 Modify 는 누른 자리가 그 점 위여야 잡힌다. */
async function drag(page: Page, from: [number, number], to: [number, number]): Promise<void> {
  await page.mouse.move(...from);
  await page.mouse.down();
  await page.mouse.move(to[0], to[1], { steps: 10 });
  await page.mouse.up();
}

/**
 * 편집기 오버레이 정리 (TASK-178 S2) — 이동 잠금 · 「사용」 · 위치 입력.
 *
 * 드래그는 양성 대조가 먼저다: 잠금을 풀고 옮겨지는 것을 본 뒤 되돌리고, 잠근 채
 * 같은 드래그가 아무것도 옮기지 않는 것을 본다(#117 — 대조 없는 음성 검증은 공허하다).
 */
test('레이아웃 편집기 — 이동 잠금 · 「사용」 · 위치 입력 (TASK-178 S2)', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'overlay-tidy');

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  // 열 때 = 배치 칸 · 이동 잠김(기억하지 않는다).
  await expect(page.getByTestId('equipment-picker')).toBeVisible();
  const lock = page.getByTestId('move-lock');
  await expect(lock).toHaveText('이동 잠김');

  const box = (await canvas.boundingBox())!;
  const at: [number, number] = [box.x + box.width * 0.4, box.y + box.height * 0.5];
  await selectTool(page, '노드', '클릭으로 노드 배치, Esc 취소');
  await page.mouse.click(...at);
  await expect(page.getByTestId('nodes-layer-count')).toHaveText('1');
  // 놓으면 오버레이 칸으로 넘어가 그 노드의 속성이 선다.
  const posX = page.getByTestId('node-pos-x');
  await expect(posX).toBeVisible();
  const x0 = await posX.inputValue();

  // 양성 대조 — 잠금을 풀면 드래그가 노드를 옮긴다.
  await selectTool(page, '선택', '위 오버레이 편집');
  await waitForNodeHitTestable(page, at);
  await lock.click();
  await expect(lock).toHaveText('이동 가능');
  await drag(page, at, [at[0] + 80, at[1]]);
  await expect(posX).not.toHaveValue(x0);
  await page.getByRole('button', { name: '되돌리기' }).click();
  await expect(posX).toHaveValue(x0);

  // 잠그면 같은 드래그가 노드를 옮기지 않는다(맵이 끌릴 뿐이다).
  await lock.click();
  await expect(lock).toHaveText('이동 잠김');
  await drag(page, at, [at[0] + 80, at[1]]);
  await expect(posX).toHaveValue(x0);

  // 위치는 칸마다 mm 정수로 입력하고 Enter 에 한 번 반영된다(계약은 m — 환산은 구현).
  await posX.fill('12500');
  await posX.press('Enter');
  // 「사용」 — 켜져 있으면 스위치뿐이고, 끄면 「사용 안 함」 글자가 선다.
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

/**
 * Modify 프로브 양성 대조 (#117) — 쓰기 모드에서 같은 드래그가 꼭짓점을 실제로
 * 옮긴다는 것을 먼저 증명해 둔다. 이것이 없으면 아래 읽기 전용 검증은 프로브가
 * 빗나가도(훅 고장·허용 오차) 통과하는 공허한 테스트가 된다.
 */
test('선택 도구 Modify — 쓰기 모드에서 꼭짓점 드래그가 영역을 실제로 바꾼다', async ({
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
  // 오른쪽 위 꼭짓점을 끈다 — 왼쪽 아래는 좁은 창에서 미니맵 밑으로 들어갈 수 있다(판정 대상은 「끌기가 영역을 바꾼다」).
  await dragZoneVertex(page, [260, 220]);
  expect(await zoneRing(page)).not.toEqual(before);
});

/**
 * 편집 카드 한 틀 (TASK-187 S5 · S7 — 디자인 4차 M16 · 질문 D).
 *
 * 카드 머리의 id 입력이 참조(링크 시작 · 도착)를 함께 고치고, 중복 id 는 그 칸의 오류로 남아
 * 반영되지 않는다. 링크의 끝은 콤보로 바꾼다. Ctrl + 클릭으로 같은 종류를 여럿 고르면 머리가
 * 「n개 선택」이 되고, 「위 맞춤」이 세 노드의 y 를 맞추며, 「사용」은 셋에 한꺼번에 쓰인다.
 * 전부 저장 뒤 API 로 확인한다 — 편집기 상태가 아니라 서버 문서가 판정이다.
 */
test('레이아웃 편집기 — 편집 카드 한 틀: id 편집 · 링크 끝 · 여러 노드 정렬 (TASK-187 S5 · S7)', async ({
  page,
  request,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, 'card-frame');

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  // 화면 좌표는 누를 때마다 다시 잰다 — 오른쪽 패널의 요소를 누르면 Playwright 가 그것을 보이게
  // 스크롤하면서 캔버스가 함께 밀리는 일이 있다(#202 실측: 47px). 캔버스 크기는 같으므로 비율 자리는
  // 같은 노드다.
  const at = async (fx: number, fy: number): Promise<[number, number]> => {
    const b = (await canvas.boundingBox())!;
    return [b.x + b.width * fx, b.y + b.height * fy];
  };
  const P1: [number, number] = [0.3, 0.3];
  const P2: [number, number] = [0.6, 0.45];
  const P3: [number, number] = [0.45, 0.65];
  const nodeCard = page.getByTestId('node-card');
  const idField = nodeCard.getByTestId('card-id');
  /** 놓자마자 그 노드가 선택돼 있다 — 머리의 id 입력으로 이름을 준다(클릭으로 다시 고르지 않는다). */
  const rename = async (next: string) => {
    await expect(idField).toBeVisible();
    await idField.fill(next);
    await idField.press('Enter');
    await expect(idField).toHaveValue(next);
    // id 변경은 피처를 통째로 다시 만든다 — 다음 프레임 전의 히트테스트는 옛 색인을 읽는다(#202 실측).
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

  // 링크 P1 → P2.
  await selectTool(page, '링크', '노드 → 노드 순서로 클릭해 연결, Esc 취소');
  await waitForNodeHitTestable(page, await at(...P1));
  await page.mouse.click(...(await at(...P1)));
  await page.waitForTimeout(400);
  await page.mouse.click(...(await at(...P2)));
  await expect(page.getByTestId('links-layer-count')).toHaveText('1');
  // 링크 카드도 같은 틀 — 머리에 id 입력과 삭제 아이콘, 시작 · 도착은 콤보. 도착을 dock-3 으로 돌린다.
  const linkCard = page.getByTestId('link-card');
  await expect(linkCard.getByTestId('card-id')).toBeVisible();
  await expect(linkCard.getByRole('button', { name: '삭제' })).toBeVisible();
  await expect(linkCard.getByRole('combobox', { name: '시작 노드' })).toHaveText('gate-1');
  await linkCard.getByRole('combobox', { name: '도착 노드' }).click();
  await page.getByRole('option', { name: 'dock-3' }).click();
  await expect(linkCard.getByRole('combobox', { name: '도착 노드' })).toHaveText('dock-3');

  // 둘째 노드를 「gate-1」 로 바꾸려 하면 「중복 id」 — 값은 그대로다.
  await selectTool(page, '선택', '위 오버레이 편집');
  await page.waitForTimeout(400);
  await waitForNodeHitTestable(page, await at(...P2));
  await page.mouse.click(...(await at(...P2)));
  await expect(idField).toHaveValue(secondId);
  await idField.fill('gate-1');
  await idField.press('Enter');
  await expect(page.getByTestId('card-id-duplicate')).toBeVisible();
  await expect(idField).toHaveValue(secondId);

  // Ctrl + 클릭으로 세 노드를 함께 고른다 — 머리 「3개 선택」 · 「정렬」 행 · id 입력 없음.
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
  // 「사용」 은 셋에 한꺼번에 — 스위치 하나.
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
  // 위 맞춤 = y 최대(현장 평면은 y 가 위) — 셋이 같은 y 에 선다.
  const ys = doc.data.nodes.map((n) => n.position.y);
  expect(Math.max(...ys) - Math.min(...ys)).toBeLessThan(1e-6);
  expect(doc.data.nodes.every((n) => n.enabled === false)).toBe(true);
});

/**
 * RBAC 읽기 전용 (#105 이월 청산) — `solution:write` 가 없는 두 역할(Operator ·
 * Manager)로 편집기에 들어가면 조회는 되고 편집 표면 전체가 잠기는지. Manager
 * 는 operate tier(시작/정지)는 갖지만 정의 쓰기는 없다 — 편집기에서는
 * Operator 와 같은 자물쇠가 걸려야 한다. draft 솔루션을 쓰므로 lifecycle 잠금
 * 경로와 분리된 순수 권한 경로다.
 *
 * admin storageState 를 상속하면 권한 경로가 실행되지 않으므로 이 블록만
 * 빈 세션으로 시작해 해당 역할로 UI 로그인한다.
 */
test.describe('레이아웃 편집기 — RBAC 읽기 전용', () => {
  test.use({ storageState: { cookies: [], origins: [] } });

  const pendingUsers: string[] = [];

  // 사용자 삭제는 논리삭제라(BR-SOL-05) 공개 경로로는 행이 사라지지 않는다 —
  // 이 정리는 204 를 받고도 매 실행 `e2e-rbac-op-*` 를 한 건씩 남겨 왔다(#113
  // 실측). id 를 이미 들고 있으므로 이름 조회 없이 강제 삭제로 바로 지운다.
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
    // 예약 사용자명(operator 등)과의 충돌을 피하는 스위트별 prefix 관용구.
    { role: 'Operator', label: 'rbac', username: 'e2e-rbac-op', password: 'e2e-rbac-op-pw-1' },
    // Manager 는 #105 이월(미검증 역할) — operate tier 라도 편집기는 잠긴다.
    { role: 'Manager', label: 'rbac-mgr', username: 'e2e-rbac-mgr', password: 'e2e-rbac-mgr-pw-1' },
  ] as const) {
    test(`${seat.role} 는 조회만 — 도구 잠금 + 캔버스 Modify 불활성 + 서버 403`, async ({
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

      // 조회는 산다 — 시드한 영역이 레이어 패널에 읽힌다.
      await expect(page.getByTestId('zones-layer-count')).toHaveText('1');

      // 헤더: 권한 잠금 캡션이 한 곳(머리 띠)에 뜨고 저장/Undo/Redo 는 렌더되지 않는다.
      await expect(page.getByTestId('layout-editor-locked')).toHaveText('편집 권한이 없습니다');
      await expect(page.getByRole('button', { name: '저장', exact: true })).toHaveCount(0);

      // 도구 레일: 조회 도구(선택·측정)만 살고 편집 도구는 잠긴다.
      await expect(page.getByRole('button', { name: '선택', exact: true })).toBeEnabled();
      await expect(page.getByRole('button', { name: '측정', exact: true })).toBeEnabled();
      for (const tool of ['영역 그리기', '노드', '링크', '포트', '설비', '삭제']) {
        await expect(page.getByRole('button', { name: tool, exact: true })).toBeDisabled();
      }

      // 캔버스도 잠긴다 (#105 이월) — 도구 버튼과 별개로, 살아 있는 '선택'
      // 도구에 Modify 가 붙어 있으면 꼭짓점 드래그가 문서를 바꾼다. 같은
      // 드래그가 쓰기 모드에서는 실제로 영역을 바꾼다(위 양성 대조 테스트).
      const before = await zoneRing(page);
      expect(before).toHaveLength(5); // 닫힌 링 = 꼭짓점 4 + 닫는 점
      await dragZoneVertex(page, [100, 100]);
      expect(await zoneRing(page)).toEqual(before);

      // 서버도 같은 경계를 강제한다 — 해당 역할 토큰의 overlay 쓰기는 403.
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

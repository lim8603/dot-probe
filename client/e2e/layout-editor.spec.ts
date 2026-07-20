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

import { apiToken } from './helpers';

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
 * 존 그리기 도구로 전환하고 **실제로 붙을 때까지** 기다린다. 도구를 누른 직후
 * 바로 클릭하면 그 클릭이 OL Draw 부착 전에 떨어져 정점 하나가 통째로 사라진다
 * (실측). 힌트 문구 전환이 부착 완료 신호다.
 */
async function selectZoneTool(page: Page): Promise<void> {
  await page.getByRole('button', { name: '존 그리기' }).click();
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

async function seedSolution(
  request: APIRequestContext,
  auth: { headers: Record<string, string> },
  label: string,
  zones?: SeedZone[],
): Promise<Seed> {
  const mapName = `e2e-editor-bg-${label}`;
  const mapRes = await request.post('/api/v1/maps', { ...auth, data: { name: mapName } });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const map = (await mapRes.json()) as { id: string };

  const packRes = await request.post(`/api/v1/maps/${map.id}/world-packs`, {
    ...auth,
    data: { world_ir: { version: '1.0', layers: {} } },
  });
  expect(packRes.ok(), `pack seed (${packRes.status()})`).toBeTruthy();
  const pack = (await packRes.json()) as { world_pack_hash: string };

  const solutionName = `e2e-editor-sol-${label}`;
  const solRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: {
      name: solutionName,
      map_id: map.id,
      world_pack_hash: pack.world_pack_hash,
      environment_profile: 'SIMULATION',
    },
  });
  expect(solRes.ok(), `solution seed (${solRes.status()})`).toBeTruthy();
  const solution = (await solRes.json()) as { id: string };

  if (zones) {
    const overlayRes = await request.put(`/api/v1/solutions/${solution.id}/overlay`, {
      ...auth,
      data: { data: { zones } },
    });
    expect(overlayRes.ok(), `overlay seed (${overlayRes.status()})`).toBeTruthy();
  }

  const seed: Seed = { solutionId: solution.id, mapId: map.id, mapName, solutionName };
  pendingSeeds.push(seed);
  return seed;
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
  const sol = await request.delete(`/api/v1/solutions/${seed.solutionId}`, auth);
  expect(sol.ok(), `teardown solution (${sol.status()})`).toBeTruthy();
  const map = await request.delete(`/api/v1/maps/${seed.mapId}`, auth);
  expect(map.ok(), `teardown map (${map.status()})`).toBeTruthy();
}

test('레이아웃 편집기 — OL 캔버스 렌더 + 배경 핀 + 상태바', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, `render-${Date.now()}`, [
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

  // 레이어 패널이 시드한 존 개수를 읽는다.
  await expect(page.getByTestId('zones-layer-count')).toHaveText('2');

  // 상태바: 초기 선택 없음 + 포인터 이동 시 m 좌표가 갱신된다.
  await expect(page.getByText('선택: 없음')).toBeVisible();
  const box = (await canvasHost.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await expect(page.getByText(/x: [\d.]+, y: [\d.]+ \(m\)/)).toBeVisible();

});

test('레이아웃 편집기 — 존 그리기 → 속성 편집 → 저장 → 서버 반영', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, `draw-${Date.now()}`);

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  const box = (await canvas.boundingBox())!;

  // 존 그리기 도구 → 폴리곤 3점 + 더블클릭 완성.
  await selectZoneTool(page);
  await drawPolygon(page, [
    [box.x + box.width * 0.25, box.y + box.height * 0.25],
    [box.x + box.width * 0.6, box.y + box.height * 0.25],
    [box.x + box.width * 0.6, box.y + box.height * 0.45],
  ]);

  // 그리기가 끝나면 새 존이 선택되고 속성 패널이 채워진다.
  const nameField = page.getByLabel('이름');
  await expect(nameField).toHaveValue('새 존');
  await expect(page.getByText(/선택: 존 "새 존"/)).toBeVisible();
  await expect(page.getByText('변경사항 있음')).toBeVisible();

  // 속성 편집 — 이름과 분류.
  await nameField.fill('픽존 A');
  await page.getByLabel('분류').click();
  await page.getByRole('option', { name: '충전존' }).click();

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
  const seed = await seedSolution(request, auth, `undo-${Date.now()}`, [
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

/**
 * 도구를 누른 뒤 힌트 문구 전환까지 기다린다 — 존 도구와 같은 이유(부착 전
 * 클릭 유실 방지).
 */
async function selectTool(page: Page, name: string, hint: string): Promise<void> {
  await page.getByRole('button', { name, exact: true }).click();
  await expect(page.getByText(hint)).toBeVisible();
}

test('레이아웃 편집기 — 노드 배치 → 링크 연결 → 저장 → 서버 반영 (TASK-059B)', async ({
  page,
  request,
}) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, `route-${Date.now()}`);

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

  // 새 링크가 선택되고 방향 속성이 기본 양방향이다.
  await expect(page.getByLabel('방향')).toBeVisible();

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();

  // 서버에 실제로 남았는지 — 편집기 상태가 아니라 API 로 확인한다.
  const saved = await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth);
  expect(saved.ok()).toBeTruthy();
  const doc = (await saved.json()) as {
    data: {
      nodes: { id: string; position: { x: number; y: number } }[];
      links: { from: string; to: string; direction: string }[];
    };
  };
  expect(doc.data.nodes).toHaveLength(2);
  expect(doc.data.links).toHaveLength(1);
  expect(doc.data.links[0].direction).toBe('Bidirectional');
  const nodeIds = doc.data.nodes.map((n) => n.id);
  expect(nodeIds).toContain(doc.data.links[0].from);
  expect(nodeIds).toContain(doc.data.links[0].to);

  // 노드를 선택해 지우면 딸린 링크가 함께 사라지고(batch 명령), undo 한 번에
  // 둘 다 복원된다 — 사용자 1동작 = 이력 1건. p1 은 방금 노드를 놓은 화면
  // 좌표라 재클릭이 확실히 맞는다.
  await selectTool(page, '선택', '위 오버레이 편집');
  await page.mouse.click(...p1);
  await expect(page.getByText(/선택: 노드/)).toBeVisible();
  await page.getByRole('button', { name: '선택 삭제' }).click();
  await expect(nodeCount).toHaveText('1');
  await expect(linkCount).toHaveText('0');

  await page.getByRole('button', { name: '되돌리기' }).click();
  await expect(nodeCount).toHaveText('2');
  await expect(linkCount).toHaveText('1');

});

test('레이아웃 편집기 — 앵커·장비 배치 → 저장 → 서버 반영', async ({ page, request }) => {
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };
  const seed = await seedSolution(request, auth, `place-${Date.now()}`);

  await page.goto(`/solutions/${seed.solutionId}/layout`);
  const canvas = page.getByTestId('layout-canvas');
  await expect(canvas.locator('.ol-viewport canvas').first()).toBeVisible();
  const box = (await canvas.boundingBox())!;

  await selectTool(page, '앵커', '클릭으로 앵커 배치, Esc 취소');
  await page.mouse.click(box.x + box.width * 0.2, box.y + box.height * 0.7);
  await expect(page.getByTestId('anchors-layer-count')).toHaveText('1');

  await selectTool(page, '장비', '클릭으로 장비 배치, Esc 취소');
  await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.7);
  await expect(page.getByTestId('equipments-layer-count')).toHaveText('1');
  // 새 장비가 선택되고 타입은 서버 목록의 기본값이 잡힌다.
  await expect(page.getByLabel('장비 타입')).toBeVisible();

  await page.getByRole('button', { name: '저장', exact: true }).click();
  await expect(page.getByText('저장됨', { exact: true })).toBeVisible();

  const saved = await request.get(`/api/v1/solutions/${seed.solutionId}/overlay`, auth);
  const doc = (await saved.json()) as {
    data: {
      anchors: { pose: { x: number; y: number; theta: number } }[];
      equipments: { equipment_type: string }[];
    };
  };
  expect(doc.data.anchors).toHaveLength(1);
  expect(doc.data.equipments).toHaveLength(1);
  expect(doc.data.equipments[0].equipment_type.length).toBeGreaterThan(0);

});

/**
 * 레이아웃 편집기 E2E (TASK-059A).
 *
 * 커버 흐름: 배경+월드팩+솔루션 시드 → 오버레이에 존 2개 주입 → 편집기 진입
 * → OpenLayers 캔버스 렌더 확인 → 배경 핀·읽기전용 표시 → 상태바 좌표/선택.
 *
 * 배경 타일 피라미드는 아직 없어 캔버스 바닥은 플레이스홀더 벡터다 — 검증
 * 대상은 "OL 이 m 좌표계 위에서 오버레이를 그린다"까지.
 */
import { expect, test } from '@playwright/test';

import { apiToken } from './helpers';

test('레이아웃 편집기 — OL 캔버스 렌더 + 배경 핀 + 상태바', async ({ page, request }) => {
  const stamp = Date.now();
  const token = await apiToken(request);
  const auth = { headers: { authorization: `Bearer ${token}` } };

  const mapRes = await request.post('/api/v1/maps', {
    ...auth,
    data: { name: `e2e-editor-bg-${stamp}` },
  });
  expect(mapRes.ok(), `map seed (${mapRes.status()})`).toBeTruthy();
  const map = (await mapRes.json()) as { id: string };

  const packRes = await request.post(`/api/v1/maps/${map.id}/world-packs`, {
    ...auth,
    data: { world_ir: { version: '1.0', layers: {} } },
  });
  expect(packRes.ok(), `pack seed (${packRes.status()})`).toBeTruthy();
  const pack = (await packRes.json()) as { world_pack_hash: string };

  const solRes = await request.post('/api/v1/solutions', {
    ...auth,
    data: {
      name: `e2e-editor-sol-${stamp}`,
      map_id: map.id,
      world_pack_hash: pack.world_pack_hash,
      environment_profile: 'SIMULATION',
    },
  });
  expect(solRes.ok(), `solution seed (${solRes.status()})`).toBeTruthy();
  const solution = (await solRes.json()) as { id: string };

  const overlayRes = await request.put(`/api/v1/solutions/${solution.id}/overlay`, {
    ...auth,
    data: {
      data: {
        zones: [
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
        ],
      },
    },
  });
  expect(overlayRes.ok(), `overlay seed (${overlayRes.status()})`).toBeTruthy();

  await page.goto(`/solutions/${solution.id}/layout`);

  // OpenLayers 가 실제로 마운트됐는지 — 뷰포트 + 캔버스 엘리먼트.
  const canvasHost = page.getByTestId('layout-canvas');
  await expect(canvasHost).toBeVisible();
  await expect(canvasHost.locator('.ol-viewport canvas')).toBeVisible();

  // 헤더: 솔루션 이름 + 배경 핀 + 배경은 읽기 전용이라는 표시.
  await expect(page.getByText(`e2e-editor-sol-${stamp}`)).toBeVisible();
  await expect(page.getByText(`배경 e2e-editor-bg-${stamp}`)).toBeVisible();
  await expect(page.getByText('읽기 전용')).toBeVisible();

  // 상태바: 초기 선택 없음 + 포인터 이동 시 m 좌표가 갱신된다.
  await expect(page.getByText('선택: 없음')).toBeVisible();
  const box = await canvasHost.boundingBox();
  expect(box).not.toBeNull();
  await page.mouse.move(box!.x + box!.width / 2, box!.y + box!.height / 2);
  await expect(page.getByText(/x: [\d.]+, y: [\d.]+ \(m\)/)).toBeVisible();

  // 정리 — 솔루션 삭제가 오버레이를 cascade 로 데려간다.
  await request.delete(`/api/v1/solutions/${solution.id}`, auth);
});

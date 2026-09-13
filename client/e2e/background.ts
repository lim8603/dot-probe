import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { expect, type APIRequestContext } from '@playwright/test';

/**
 * 배경 하나에 발행 버전 하나를 올린다 — 실파이프라인(임포트 → 발행 작업 → 타일).
 *
 * ADR-067 이후 승격 게이트 (a) 는 **핀된 배경 버전** 위에서 월드 IR 을 조립한다.
 * 버전이 없는 배경의 솔루션은 승격되지 않으므로, 승격까지 가는 spec 은 솔루션을
 * 만들기 **전에** 이 헬퍼로 버전을 발행한다(생성 시 최신 버전을 핀한다).
 */
export async function publishBackgroundVersion(
  request: APIRequestContext,
  auth: { headers: { Authorization: string } },
  mapId: string,
  /**
   * 같은 도면을 같은 배경에 다시 올리면 서버가 409 로 거절한다(내용 해시 = 도면 + 매핑 + CRS).
   * 두 번째 버전이 필요한 spec 은 원점을 옮겨 **다른 CRS** 로 발행한다.
   */
  originX = 0,
): Promise<string> {
  const dxf = await readFile(fileURLToPath(new URL('fixtures/site-plan.dxf', import.meta.url)));
  const staged = (await (
    await request.post('/api/v1/map-imports', {
      ...auth,
      multipart: { file: { name: 'site-plan.dxf', mimeType: 'application/dxf', buffer: dxf } },
    })
  ).json()) as { import_id: string; layers: Array<{ name: string }>; detected_unit_scale?: number };

  const job = (await (
    await request.post(`/api/v1/maps/${mapId}/versions`, {
      ...auth,
      data: {
        import_id: staged.import_id,
        source_filename: 'site-plan.dxf',
        layer_mapping: staged.layers.map((l) => ({ layer: l.name, semantic: 'drawing' })),
        crs: {
          unit_scale: staged.detected_unit_scale ?? 0.001,
          origin_x: originX,
          origin_y: 0,
          y_axis_down: false,
        },
      },
    })
  ).json()) as { id: string };

  // 발행은 202 + 작업 폴링이다 (ADR-028 §7).
  for (let i = 0; ; i += 1) {
    const state = (await (
      await request.get(`/api/v1/maps/${mapId}/version-jobs/${job.id}`, auth)
    ).json()) as { status: string; map_version_id?: string; error?: string };
    expect(state.status, `배경 발행 실패: ${state.error ?? ''}`).not.toBe('failed');
    if (state.map_version_id) return state.map_version_id;
    expect(i, '배경 발행이 30초 안에 끝나지 않았다').toBeLessThan(60);
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
}

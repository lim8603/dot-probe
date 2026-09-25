import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { expect, type APIRequestContext } from '@playwright/test';

/**
 * Publishes one version on a background through the real pipeline (import, publish job, tiles).
 *
 * Promotion gate (a) assembles the world IR on the pinned background version, so a solution
 * whose background has no version is never promoted. Specs that go as far as promotion call
 * this before creating the solution, which pins the latest version on creation. See ADR-067.
 */
export async function publishBackgroundVersion(
  request: APIRequestContext,
  auth: { headers: { Authorization: string } },
  mapId: string,
  /**
   * The server rejects the same drawing on the same background with 409 (content hash =
   * drawing + mapping + CRS). A spec that needs a second version shifts the origin to publish
   * under a different CRS.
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

  // Publishing answers 202 with a job to poll. See ADR-028.
  for (let i = 0; ; i += 1) {
    const state = (await (
      await request.get(`/api/v1/maps/${mapId}/version-jobs/${job.id}`, auth)
    ).json()) as { status: string; map_version_id?: string; error?: string };
    expect(state.status, `background publish failed: ${state.error ?? ''}`).not.toBe('failed');
    if (state.map_version_id) return state.map_version_id;
    expect(i, 'background publish did not finish within 30 s').toBeLessThan(60);
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
}

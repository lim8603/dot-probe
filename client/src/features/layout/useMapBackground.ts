/**
 * The published background version a map view draws underneath (ADR-028).
 *
 * The site extent comes from the import output: the server derives it from the version's CRS and
 * drawing bounding box. A background with no published version (not imported yet) yields `null`,
 * and the caller falls back to the default extent and a placeholder, so the editor still opens
 * before import.
 *
 * Which version: when the solution pins one (`versionId`, ADR-020), only that version is read, so
 * newly published versions do not move this view. Without a pin (a background before publishing,
 * or a background viewed outside a solution) the latest version is used.
 */
import { useEffect, useState } from 'react';
import type { Extent } from 'ol/extent';

import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';

type MapVersion = components['schemas']['MapVersion'];

export interface MapBackground {
  version: MapVersion;
  /** Server-derived site extent, in OL `Extent` order `[minX, minY, maxX, maxY]`. */
  extent: Extent;
}

export interface MapBackgroundState {
  background: MapBackground | null;
  loading: boolean;
}

export function useMapBackground(
  mapId: string | null | undefined,
  versionId?: string | null,
): MapBackgroundState {
  const key = mapId ? `${mapId}/${versionId ?? ''}` : '';
  const [state, setState] = useState<MapBackgroundState>({ background: null, loading: !!mapId });
  const [prevKey, setPrevKey] = useState(key);

  if (key !== prevKey) {
    setPrevKey(key);
    // When the background changes, drop the old extent at once: overlays drawn on a stale extent
    // appear misplaced.
    setState({ background: null, loading: !!mapId });
  }

  useEffect(() => {
    // The key-change block above already set `{ background: null, loading: !!mapId }`, so an empty key
    // needs no setState here (avoids a cascading render).
    if (!mapId) return undefined;
    const controller = new AbortController();
    const request: Promise<MapVersion | undefined> = versionId
      ? apiClient.get<MapVersion>(`/maps/${mapId}/versions/${versionId}`, { signal: controller.signal })
      : apiClient
          .get<Paged<MapVersion>>(
            `/maps/${mapId}/versions${buildPageQuery({
              page: 0,
              pageSize: 1,
              sort: 'version_no:desc',
              filters: {},
            })}`,
            { signal: controller.signal },
          )
          .then((paged) => paged.items[0]);
    void request
      .then((version) => {
        if (controller.signal.aborted) return;
        setState({
          background: version
            ? {
                version,
                extent: [
                  version.extent.min_x,
                  version.extent.min_y,
                  version.extent.max_x,
                  version.extent.max_y,
                ],
              }
            : null,
          loading: false,
        });
      })
      .catch(() => {
        // Background tiles are supplementary: a failure falls back instead of blocking editing.
        if (!controller.signal.aborted) setState({ background: null, loading: false });
      });
    return () => controller.abort();
  }, [mapId, versionId]);

  return mapId ? state : { background: null, loading: false };
}

/**
 * Published versions of a background (`MapVersion`, ADR-028), the unit a solution pins
 * (ADR-020). A separate axis from world packs (`useWorldPacks`).
 */
import { useEffect, useState } from 'react';

import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { type components } from '../../api/types';

export type MapVersion = components['schemas']['MapVersion'];

export interface MapVersionsState {
  /** Newest first (`version_no` descending). */
  versions: MapVersion[];
  loading: boolean;
}

export function useMapVersions(mapId: string | null | undefined): MapVersionsState {
  const key = mapId ?? '';
  const [state, setState] = useState<{ versions: MapVersion[]; loadedFor: string }>({ versions: [], loadedFor: '' });

  useEffect(() => {
    if (!key) return undefined;
    let cancelled = false;
    void fetchAllPages<MapVersion>(`/maps/${key}/versions`, { sort: 'version_no:desc' })
      .then((versions) => {
        if (!cancelled) setState({ versions, loadedFor: key });
      })
      .catch(() => {
        if (!cancelled) setState({ versions: [], loadedFor: key });
      });
    return () => {
      cancelled = true;
    };
  }, [key]);

  const current = key !== '' && state.loadedFor === key;
  return { versions: current ? state.versions : [], loading: key !== '' && !current };
}

/** One pinned version; `null` when there is no pin or it was deleted. */
export function useMapVersion(mapId: string | null | undefined, versionId: string | null | undefined): MapVersion | null {
  // The path is `/maps/{map}/versions/{version}`. Without `/versions/` the server answers 404,
  // which this hook swallows as `null`, so a solution with a pinned version would look as if
  // it had none.
  const key = mapId && versionId ? `${mapId}/versions/${versionId}` : '';
  const [state, setState] = useState<{ version: MapVersion | null; loadedFor: string }>({ version: null, loadedFor: '' });

  useEffect(() => {
    if (!key) return undefined;
    let cancelled = false;
    void apiClient
      .get<MapVersion>(`/maps/${key}`)
      .then((version) => {
        if (!cancelled) setState({ version, loadedFor: key });
      })
      .catch(() => {
        if (!cancelled) setState({ version: null, loadedFor: key });
      });
    return () => {
      cancelled = true;
    };
  }, [key]);

  return key !== '' && state.loadedFor === key ? state.version : null;
}

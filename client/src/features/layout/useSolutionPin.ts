/**
 * What the editor header shows as the thing being edited: solution name, lifecycle and the pinned
 * background.
 *
 * A solution pins its background version from draft onward (ADR-020). The editor only reads the
 * pin; re-pinning is done on the solution detail page.
 */
import { useEffect, useState } from 'react';

import { apiClient } from '../../api/client';
import type { components } from '../../api/generated';

type Solution = components['schemas']['Solution'];
type BackgroundMap = components['schemas']['Map'];

export interface SolutionPin {
  solutionName: string;
  lifecycle: string | null;
  /** Pinned background id; the key for opening its published version (tiles, extent) (ADR-028). */
  mapId: string | null;
  /**
   * Pinned background version whose tiles and extent the editor uses; null for a background not
   * published yet.
   */
  mapVersionId: string | null;
  mapName: string;
  /** First 8 characters of the solution's world pack hash (not a background hash). */
  shortHash: string;
  /**
   * Owning organization; filters the protocol catalog (standard + this organization) that port
   * cards read (ADR-063).
   */
  organizationId: string | null;
  loading: boolean;
}

const EMPTY: SolutionPin = {
  solutionName: '',
  lifecycle: null,
  mapId: null,
  mapVersionId: null,
  mapName: '',
  shortHash: '',
  organizationId: null,
  loading: true,
};

export function useSolutionPin(solutionId: string | undefined): SolutionPin {
  const [pin, setPin] = useState<SolutionPin>(EMPTY);

  useEffect(() => {
    if (!solutionId) return undefined;
    const controller = new AbortController();
    const { signal } = controller;

    void (async () => {
      try {
        const solution = await apiClient.get<Solution>(`/solutions/${solutionId}`, { signal });
        if (signal.aborted) return;
        // The background name is supplementary; a failure does not block editing.
        let mapName = '';
        try {
          const map = await apiClient.get<BackgroundMap>(`/maps/${solution.map_id}`, { signal });
          mapName = map.name;
        } catch {
          mapName = '';
        }
        if (signal.aborted) return;
        setPin({
          solutionName: solution.name,
          lifecycle: solution.lifecycle ?? null,
          mapId: solution.map_id,
          mapVersionId: solution.map_version_id ?? null,
          mapName,
          shortHash: (solution.world_pack_hash ?? '').slice(0, 8),
          organizationId: solution.organization_id ?? null,
          loading: false,
        });
      } catch {
        if (!signal.aborted) setPin((prev) => ({ ...prev, loading: false }));
      }
    })();

    return () => controller.abort();
  }, [solutionId]);

  return pin;
}

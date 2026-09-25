/**
 * Run mode and simulators: pure helpers and the candidate query (ADR-070).
 *
 * Kept apart from the component file `RunModeFields.tsx` for
 * react-refresh/only-export-components.
 */
import { useEffect, useState } from 'react';

import { apiClient, buildPageQuery } from '../../api/client';
import { type Paged, type components } from '../../api/types';

/**
 * List row. Derived columns such as the package name and release version come from the
 * list's view, so its shape differs from a write response.
 */
export type SwInstanceRow = components['schemas']['SwInstance'];

/**
 * The screen knows two run modes. The server column `environment_profile` can also hold
 * `SHADOW` and `CANARY`, but those have no run meaning, so the screen does not show them.
 * The decision matches the server's: `LIVE` or not.
 */
export const RUN_MODES = ['SIMULATION', 'LIVE'] as const;
export type RunMode = (typeof RUN_MODES)[number];

export function runModeOf(profile: string | null | undefined): RunMode {
  return profile === 'LIVE' ? 'LIVE' : 'SIMULATION';
}

/** Whether this solution must name its two simulators; starting uses the same decision. */
export function needsSimulators(profile: string | null | undefined): boolean {
  return runModeOf(profile) === 'SIMULATION';
}

/**
 * Simulator candidates: every software install.
 *
 * The server sees the two fields only as `sw_instances` foreign keys; nothing marks an
 * install as an order simulator yet (package families have no kind column). So the screen
 * does not narrow either: a wrong filter would silently drop a valid candidate and leave the
 * user with "nothing to choose". Instead each item shows package, version and host so the
 * user can tell them apart.
 */
export function useSimulatorCandidates(): { items: SwInstanceRow[]; loading: boolean } {
  const [state, setState] = useState<{ items: SwInstanceRow[]; loading: boolean }>({
    items: [],
    loading: true,
  });

  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<Paged<SwInstanceRow>>(
        `/sw-instances${buildPageQuery({ page: 0, pageSize: 100, filters: {}, sort: 'package_name:asc' })}`,
      )
      .then((paged) => {
        if (!cancelled) setState({ items: paged.items, loading: false });
      })
      .catch(() => {
        if (!cancelled) setState({ items: [], loading: false });
      });
    return () => {
      cancelled = true;
    };
  }, []);

  return state;
}

/** "probe-simorder 1.4.0 · sim-01"; the combo items and the read-only display use the same text. */
export function simulatorLabel(row: SwInstanceRow): string {
  const head = [row.package_name, row.release_version].filter(Boolean).join(' ');
  return head ? `${head} · ${row.host_name}` : row.host_name;
}

/** Name of the chosen install; a shortened id when the list is not loaded or the id is not a candidate. */
export function simulatorName(id: string | null | undefined, items: SwInstanceRow[]): string | null {
  if (!id) return null;
  const row = items.find((r) => r.id === id);
  return row ? simulatorLabel(row) : id.slice(0, 8);
}

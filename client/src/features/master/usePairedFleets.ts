import { useCallback, useEffect, useState } from 'react';
import { apiClient } from '../../api/client';
import type { components } from '../../api/types';

type FleetPair = components['schemas']['FleetPair'];
type SwInstance = components['schemas']['SwInstance'];

/** A fleet install that is one of a redundant pair. */
export interface PairedFleet {
  installId: string;
  packageId: string;
  host: string;
  /** The pair's saved settings have yet to go to this host: they go with the next install. */
  awaits: boolean;
}

/** The fleet an install from this row would start again: the row itself, or the one its agent's package runs. */
export function pairedFleetOf(
  paired: readonly PairedFleet[],
  row: Pick<SwInstance, 'id' | 'host_name' | 'agent_id'>,
  packageId: string,
): PairedFleet | null {
  if (!row.agent_id) return paired.find((fleet) => fleet.installId === row.id) ?? null;
  const host = row.host_name.toLowerCase();
  return paired.find((fleet) => fleet.packageId === packageId && fleet.host.toLowerCase() === host) ?? null;
}

/**
 * The fleet installs that stand in a redundant pair, so that installing one can say beforehand that the
 * fleet starts again, and stopping one can ask. A list that cannot be read leaves those words out; the
 * server refuses what may not be done either way.
 *
 * @returns The installs, and a function that reads them again.
 */
export function usePairedFleets(): [readonly PairedFleet[], () => void] {
  const [paired, setPaired] = useState<readonly PairedFleet[]>([]);
  const [round, setRound] = useState(0);
  useEffect(() => {
    const left = new AbortController();
    const { signal } = left;
    const read = async () => {
      const pairs = await apiClient.get<FleetPair[]>('/fleet-pairs', { signal });
      const sides = pairs.flatMap((pair) => [
        { install: pair.main_install_id, awaits: pair.main_awaits_install },
        { install: pair.backup_install_id, awaits: pair.backup_awaits_install },
      ]);
      const rows = await Promise.all(
        sides.map(async ({ install, awaits }): Promise<PairedFleet | null> => {
          if (!install) return null;
          const row = await apiClient.get<SwInstance>(`/sw-instances/${install}`, { signal }).catch(() => null);
          return row && { installId: install, packageId: row.package_id, host: row.host_name, awaits };
        }),
      );
      if (!signal.aborted) setPaired(rows.filter((row) => row !== null));
    };
    read().catch(() => undefined);
    return () => left.abort();
  }, [round]);
  return [paired, useCallback(() => setRound((n) => n + 1), [])];
}

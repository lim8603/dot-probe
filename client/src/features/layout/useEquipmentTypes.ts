/**
 * Equipment kind names for the kind select of legacy equipment placements (those without an
 * `equipment_id`).
 *
 * The server (`GET /equipment-kinds`) owns the list; the names are fetched once per session. A
 * failed read is said with a retry rather than covered by a list of our own, and a stored kind
 * outside the list is kept as is.
 */
import { useCallback, useEffect, useMemo, useState } from 'react';

import { apiClient } from '../../api/client';
import { type components } from '../../api/types';

type EquipmentKindDef = components['schemas']['EquipmentKindDef'];

/** The kind names read so far, why the last read failed (`null` = it did not), and a retry. */
export interface EquipmentTypeNames {
  names: readonly string[];
  error: string | null;
  retry: () => void;
}

let namesPromise: Promise<string[]> | null = null;
function fetchNames(): Promise<string[]> {
  namesPromise ??= apiClient
    .get<EquipmentKindDef[]>('/equipment-kinds')
    .then((defs) => defs.map((d) => d.kind))
    .catch((error: unknown) => {
      namesPromise = null; // Failures are not cached, so a retry reads again.
      throw error;
    });
  return namesPromise;
}

const NO_NAMES: readonly string[] = [];

export function useEquipmentTypeNames(): EquipmentTypeNames {
  const [names, setNames] = useState<readonly string[]>(NO_NAMES);
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let alive = true;
    fetchNames()
      .then((result) => {
        if (!alive) return;
        setNames(result);
        setError(null);
      })
      .catch((failure: unknown) => {
        if (alive) setError(failure instanceof Error ? failure.message : String(failure));
      });
    return () => {
      alive = false;
    };
  }, [attempt]);
  const retry = useCallback(() => setAttempt((n) => n + 1), []);
  return useMemo(() => ({ names, error, retry }), [names, error, retry]);
}

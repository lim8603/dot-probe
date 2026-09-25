/**
 * Equipment kind names for the kind select of legacy equipment placements (those without an
 * `equipment_id`).
 *
 * The server (`GET /equipment-kinds`) is the source of truth; the names are fetched once per
 * session. On failure a built-in snapshot is used. A stored kind outside the list is kept as is,
 * so a stale fallback cannot damage data.
 */
import { useEffect, useState } from 'react';

import { apiClient } from '../../api/client';
import { type components } from '../../api/types';

type EquipmentKindDef = components['schemas']['EquipmentKindDef'];

const FALLBACK_EQUIPMENT_KINDS = [
  'Charger',
  'SwapStation',
  'Shutter',
  'Door',
  'Conveyor',
  'Elevator',
  'Workstation',
];

let namesPromise: Promise<string[]> | null = null;
function fetchNames(): Promise<string[]> {
  namesPromise ??= apiClient
    .get<EquipmentKindDef[]>('/equipment-kinds')
    .then((defs) => defs.map((d) => d.kind))
    .catch(() => {
      namesPromise = null; // Failures are not cached; the next mount retries.
      return FALLBACK_EQUIPMENT_KINDS;
    });
  return namesPromise;
}

export function useEquipmentTypeNames(): string[] {
  const [names, setNames] = useState<string[]>(FALLBACK_EQUIPMENT_KINDS);
  useEffect(() => {
    let alive = true;
    void fetchNames().then((result) => {
      if (alive && result.length > 0) setNames(result);
    });
    return () => {
      alive = false;
    };
  }, []);
  return names;
}

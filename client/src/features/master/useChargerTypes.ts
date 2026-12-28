import { useEffect, useState } from 'react';
import { fetchAllPages } from '../../api/pages';
import type { components } from '../../api/types';

type EquipmentType = components['schemas']['EquipmentType'];

/**
 * Every charger type, sorted by name; `null` until read. `failed` tells a read that did not come
 * back from one that found none.
 */
export function useChargerTypes(): { types: EquipmentType[] | null; failed: boolean } {
  const [read, setRead] = useState<{ types: EquipmentType[] | null; failed: boolean }>({ types: null, failed: false });
  useEffect(() => {
    const controller = new AbortController();
    fetchAllPages<EquipmentType>('/equipment-types', { sort: 'name:asc', filters: { kind: 'Charger' } }, controller.signal)
      .then((types) => setRead({ types, failed: false }))
      .catch(() => {
        if (!controller.signal.aborted) setRead({ types: null, failed: true });
      });
    return () => controller.abort();
  }, []);
  return read;
}

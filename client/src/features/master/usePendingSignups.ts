import { useEffect, useState } from 'react';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged, components } from '../../api/types';

type User = components['schemas']['User'];

/**
 * How many accounts asked for from the sign-in page wait to be activated; `0` until read. A read that
 * fails leaves the last count, as the list beside it says the server did not answer.
 *
 * @param enabled - Only one who may activate them is told.
 * @param revision - A value that is new after every read of the list, so the count follows it.
 */
export function usePendingSignups(enabled: boolean, revision: unknown): number {
  const [count, setCount] = useState(0);
  useEffect(() => {
    if (!enabled) return undefined;
    let live = true;
    apiClient
      .get<Paged<User>>(`/users${buildPageQuery({ page: 0, pageSize: 1, filters: { state: 'Inactive' } })}`)
      .then(
        (paged) => live && setCount(paged.total),
        () => undefined,
      );
    return () => {
      live = false;
    };
  }, [enabled, revision]);
  return enabled ? count : 0;
}

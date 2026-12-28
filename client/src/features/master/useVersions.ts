import { useCallback, useEffect, useState } from 'react';
import { apiClient } from '../../api/client';

export interface VersionListState<T> {
  /** `null` = not available yet (loading, or no key). */
  items: T[] | null;
  error: string | null;
  /** Re-reads the lineage after a save or restore. */
  refresh: () => void;
}

/**
 * `GET /{domain}/{id}/pins`: solutions referencing this row. The referencing-solutions table and
 * the save bar's pin note (`pinNoteFor`) read the same list.
 */
export function useReferenceList<T>(domain: string, id: string | null | undefined): VersionListState<T> {
  return useArrayResource<T>(id ? `/${domain}/${id}/pins` : '');
}

/**
 * `GET /{domain}/{id}/versions`: version lineage for domains that return a plain array.
 * Backgrounds return a paged response and use `useMapVersions` instead.
 *
 * When the key changes, the previous result is dropped during render; clearing it inside the
 * effect would show the previous row's lineage as the new row's for a frame.
 */
export function useVersionList<T>(domain: string, id: string | null | undefined): VersionListState<T> {
  return useArrayResource<T>(id ? `/${domain}/${id}/versions` : '');
}

function useArrayResource<T>(key: string): VersionListState<T> {
  const [fetched, setFetched] = useState<{ key: string; items: T[]; error: string | null } | null>(null);
  const [prevKey, setPrevKey] = useState(key);
  const [reloadToken, setReloadToken] = useState(0);

  if (key !== prevKey) {
    setPrevKey(key);
    if (fetched) setFetched(null);
  }

  useEffect(() => {
    if (!key) return undefined;
    let cancelled = false;
    void apiClient
      .get<T[]>(key)
      .then((items) => {
        if (!cancelled) setFetched({ key, items, error: null });
      })
      .catch((err: unknown) => {
        if (!cancelled) setFetched({ key, items: [], error: err instanceof Error ? err.message : String(err) });
      });
    return () => {
      cancelled = true;
    };
  }, [key, reloadToken]);

  const refresh = useCallback(() => {
    setFetched(null);
    setReloadToken((token) => token + 1);
  }, []);

  const current = key && fetched?.key === key ? fetched : null;
  return {
    items: current && !current.error ? current.items : null,
    error: current?.error ?? null,
    refresh,
  };
}

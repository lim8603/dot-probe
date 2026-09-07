import { useCallback, useEffect, useState } from 'react';
import { apiClient } from '../../api/client';

export interface VersionListState<T> {
  /** `null` = 아직 없다(불러오는 중 · 키 없음). */
  items: T[] | null;
  error: string | null;
  /** 저장 · 되돌리기 뒤 계보를 다시 읽을 때. */
  refresh: () => void;
}

/**
 * `GET /{domain}/{id}/pins` — 이 행을 참조하는 솔루션(규약 · 작업지시서 · 작업양식 · 배열).
 * 참조 솔루션 표와 저장 막대의 핀 안내([[pinNoteFor]])가 같은 목록을 읽는다.
 */
export function useReferenceList<T>(domain: string, id: string | null | undefined): VersionListState<T> {
  return useArrayResource<T>(id ? `/${domain}/${id}/pins` : '');
}

/**
 * `GET /{domain}/{id}/versions` — 규약 · 작업지시서 · 작업양식의 버전 계보(TASK-177 S0 ·
 * 배열 응답). 배경은 페이지드 응답이라 [[useMapVersions]] 가 따로 있다.
 *
 * 키가 바뀌면 이전 결과를 **렌더 중에** 폐기한다 — effect 안에서 비우면 한 프레임 동안
 * 이전 행의 계보가 새 행의 것인 척 보인다(`useMapVersions` 와 같은 규율).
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

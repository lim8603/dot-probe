/**
 * 오버레이 단일 문서 로드/저장 훅.
 *
 * 컬렉션이 아니라 문서 하나라 `useCrudResource`(목록·페이징·필터 전제)와 형태가
 * 어긋난다 — #095 작업지시서에서 쓴 것과 같은 임피던스 판단으로, 여기서는
 * `apiClient` 를 직접 쓴다.
 *
 * 서버 규약(TASK-059A): 아직 그린 게 없는 솔루션도 404 가 아니라 `version: 0`
 * 의 빈 오버레이로 읽힌다. 저장은 draft 전용이며 412(충돌)/409(live) 를 구분해
 * 올린다.
 */
import { useCallback, useEffect, useState } from 'react';

import { apiClient } from '../../api/client';
import { ApiError } from '../../api/types';
import {
  EMPTY_OVERLAY,
  type OverlayDocument,
  parseOverlay,
  serializeOverlay,
} from './overlayTypes';

interface OverlayResponse {
  solution_id: string;
  data: unknown;
  version: number;
}

export type SaveOutcome = 'saved' | 'conflict' | 'refused' | 'error';

export interface OverlayDocumentState {
  doc: OverlayDocument;
  /** 서버가 마지막으로 확인해 준 판(= 저장 기준선). dirty 판정에 쓴다. */
  loading: boolean;
  loadError: string | null;
  saving: boolean;
  /** 412 — 다른 사용자가 먼저 저장함. 배너 + 다시 불러오기 안무. */
  conflict: boolean;
  /** 409 — live/retired 솔루션이라 편집이 거부됨. */
  refusedReason: string | null;
  setDoc: (next: OverlayDocument) => void;
  save: (doc: OverlayDocument) => Promise<SaveOutcome>;
  reload: () => Promise<void>;
}

export function useOverlayDocument(solutionId: string | undefined): OverlayDocumentState {
  const [doc, setDoc] = useState<OverlayDocument>(EMPTY_OVERLAY);
  const [etag, setEtag] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [conflict, setConflict] = useState(false);
  const [refusedReason, setRefusedReason] = useState<string | null>(null);

  const fetchDoc = useCallback(
    async (signal?: AbortSignal) => {
      if (!solutionId) return;
      setLoading(true);
      setLoadError(null);
      try {
        const { data, etag: tag } = await apiClient.getWithMeta<OverlayResponse>(
          `/solutions/${solutionId}/overlay`,
          { signal },
        );
        if (signal?.aborted) return;
        setDoc(parseOverlay(data.data));
        setEtag(tag);
        setConflict(false);
      } catch (err) {
        if (signal?.aborted) return;
        setLoadError(err instanceof Error ? err.message : String(err));
      } finally {
        if (!signal?.aborted) setLoading(false);
      }
    },
    [solutionId],
  );

  useEffect(() => {
    const controller = new AbortController();
    void fetchDoc(controller.signal);
    return () => controller.abort();
  }, [fetchDoc]);

  const save = useCallback(
    async (next: OverlayDocument): Promise<SaveOutcome> => {
      if (!solutionId) return 'error';
      setSaving(true);
      setConflict(false);
      setRefusedReason(null);
      try {
        const { data, etag: tag } = await apiClient.putWithMeta<OverlayResponse>(
          `/solutions/${solutionId}/overlay`,
          { data: serializeOverlay(next) },
          etag ? { ifMatch: etag } : undefined,
        );
        // 응답을 그대로 반영해 저장 직후 재조회를 생략한다(#093 putWithMeta 관용구).
        setDoc(parseOverlay(data.data));
        setEtag(tag);
        return 'saved';
      } catch (err) {
        if (err instanceof ApiError && err.status === 412) {
          setConflict(true);
          return 'conflict';
        }
        if (err instanceof ApiError && err.status === 409) {
          setRefusedReason(err.message);
          return 'refused';
        }
        return 'error';
      } finally {
        setSaving(false);
      }
    },
    [solutionId, etag],
  );

  const reload = useCallback(async () => {
    await fetchDoc();
  }, [fetchDoc]);

  return {
    doc,
    loading,
    loadError,
    saving,
    conflict,
    refusedReason,
    setDoc,
    save,
    reload,
  };
}

/**
 * Loads and saves the solution overlay, a single document.
 *
 * It is one document, not a collection, so `useCrudResource` (built around lists, paging and
 * filters) does not fit; this uses `apiClient` directly.
 *
 * A solution with nothing drawn yet reads as an empty overlay at `version: 0`, not a 404. Saving
 * applies to drafts only and reports 412 (conflict) and 409 (live solution) separately.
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

/** How a save ended; a failure that is neither a conflict nor a refusal carries its reason. */
export type SaveOutcome = 'saved' | 'conflict' | 'refused' | { failed: string };

export interface OverlayDocumentState {
  /** Last version the server confirmed; the save baseline. */
  doc: OverlayDocument;
  loading: boolean;
  loadError: string | null;
  saving: boolean;
  /** 412: another user saved first. Shows a banner with a reload action. */
  conflict: boolean;
  /** 409: the solution is live or retired, so editing is refused. */
  refusedReason: string | null;
  setDoc: (next: OverlayDocument) => void;
  save: (doc: OverlayDocument) => Promise<SaveOutcome>;
  reload: () => Promise<void>;
}

/** A loaded document with the solution it belongs to, so another solution's never shows. */
interface HeldOverlay {
  solutionId: string | undefined;
  doc: OverlayDocument;
  etag: string | null;
}

export function useOverlayDocument(solutionId: string | undefined): OverlayDocumentState {
  const [held, setHeld] = useState<HeldOverlay>({ solutionId, doc: EMPTY_OVERLAY, etag: null });
  // Derived rather than reset in an effect: the render that names a new solution already draws
  // nothing of the previous one, even while its document is still loading or failed to load.
  const own = held.solutionId === solutionId;
  const doc = own ? held.doc : EMPTY_OVERLAY;
  const etag = own ? held.etag : null;
  const setDoc = useCallback(
    (next: OverlayDocument) =>
      setHeld((prev) => ({ solutionId, doc: next, etag: prev.solutionId === solutionId ? prev.etag : null })),
    [solutionId],
  );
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
        setHeld({ solutionId, doc: parseOverlay(data.data), etag: tag });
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
      if (!solutionId) return { failed: 'no solution' };
      setSaving(true);
      setConflict(false);
      setRefusedReason(null);
      try {
        const { data, etag: tag } = await apiClient.putWithMeta<OverlayResponse>(
          `/solutions/${solutionId}/overlay`,
          { data: serializeOverlay(next) },
          etag ? { ifMatch: etag } : undefined,
        );
        // Use the response as is, so no refetch is needed after saving.
        setHeld({ solutionId, doc: parseOverlay(data.data), etag: tag });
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
        return { failed: err instanceof Error ? err.message : String(err) };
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

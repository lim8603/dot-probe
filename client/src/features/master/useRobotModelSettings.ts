import { useCallback, useEffect, useState } from 'react';
import { apiClient } from '../../api/client';
import type { ModelSettings, RobotModelSettings } from './robotSettingsTypes';

const pathOf = (modelId: string) => `/robot-models/${modelId}/robot-settings`;

type Read = { modelId: string; data: RobotModelSettings; etag: string | null } | { modelId: string; failed: string };

export interface RobotModelSettingsRead {
  data: RobotModelSettings | null;
  /** Why they could not be read; null while reading and once read. */
  failed: string | null;
  /** Reads them again, as after another person changed the model. */
  refresh: () => void;
  /**
   * Replaces the settings over the version read.
   *
   * @throws `ApiError`: 412 when the model changed since, 422 with every value refused.
   */
  save: (settings: ModelSettings) => Promise<void>;
}

/**
 * A robot model's settings; nothing is read without a `modelId`. They share the model's version, so
 * `version` (the model's `updated_at`) reads them again once either one was saved.
 */
export function useRobotModelSettings(modelId: string | null, version: string | null): RobotModelSettingsRead {
  const [read, setRead] = useState<Read | null>(null);
  const [round, setRound] = useState(0);
  useEffect(() => {
    if (!modelId) return;
    const controller = new AbortController();
    apiClient
      .getWithMeta<RobotModelSettings>(pathOf(modelId), { signal: controller.signal })
      .then(({ data, etag }) => setRead({ modelId, data, etag }))
      .catch((error: unknown) => {
        if (controller.signal.aborted) return;
        setRead({ modelId, failed: error instanceof Error ? error.message : String(error) });
      });
    return () => controller.abort();
  }, [modelId, version, round]);

  // What was read for another model is never shown for this one.
  const held = read && read.modelId === modelId ? read : null;
  const data = held && 'data' in held ? held.data : null;
  const etag = held && 'data' in held ? held.etag : null;
  const refresh = useCallback(() => setRound((n) => n + 1), []);
  const save = useCallback(
    async (settings: ModelSettings) => {
      if (!modelId) return;
      const saved = await apiClient.putWithMeta<RobotModelSettings>(
        pathOf(modelId),
        { settings },
        etag ? { ifMatch: etag } : undefined,
      );
      setRead({ modelId, data: saved.data, etag: saved.etag });
    },
    [modelId, etag],
  );
  return { data, failed: held && 'failed' in held ? held.failed : null, refresh, save };
}

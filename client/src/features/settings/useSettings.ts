import { useCallback, useEffect, useMemo, useState } from 'react';
import { apiClient } from '../../api/client';
import type { components } from '../../api/types';

export type Setting = components['schemas']['Setting'];

/** 서버 `entities::settings::KNOWN` 과 마주 보는 키 — 여기 없는 키는 서버가 404 다. */
export const SETTING_KEYS = {
  batchPrefixRobot: 'batch.default_prefix.robot',
  batchPrefixEquipment: 'batch.default_prefix.equipment',
  batchPrefixPayload: 'batch.default_prefix.payload',
  /** 승격 게이트 `chargers_enough` 의 비율 (0..=1) — TASK-165 S1. */
  gateChargerRatio: 'gate.charger_ratio',
} as const;

export type BatchKind = 'robot' | 'equipment' | 'payload';

const BATCH_KEY: Record<BatchKind, string> = {
  robot: SETTING_KEYS.batchPrefixRobot,
  equipment: SETTING_KEYS.batchPrefixEquipment,
  payload: SETTING_KEYS.batchPrefixPayload,
};

export interface SettingsLookup {
  /** key → 값. 아직 안 왔으면 빈 객체. */
  values: Record<string, unknown>;
  loading: boolean;
  error: string | null;
  refresh: () => void;
  /** `PUT /settings/{key}` — 관리자 이상. 저장 뒤 목록을 다시 읽는다. */
  save: (key: string, value: unknown) => Promise<void>;
}

/**
 * 솔루션 서버 전역 설정 (TASK-176 ⑨ · Master #190 판정 8).
 *
 * 값은 서버 `solution_settings` 한 벌이고 화면마다 개별 조회하지 않는다. 일괄 추가
 * 다이얼로그가 접두어 기본값을 여기서 읽어 **미리 채운다** — 사람이 고칠 수 있고,
 * 사람이 없는 경로(API)에서는 서버가 같은 값을 쓴다.
 */
export function useSettings(): SettingsLookup {
  const [fetched, setFetched] = useState<{ values: Record<string, unknown>; error: string | null } | null>(null);
  const [tick, setTick] = useState(0);

  useEffect(() => {
    let cancelled = false;
    apiClient
      .get<Setting[]>('/settings')
      .then((rows) => {
        if (cancelled) return;
        setFetched({ values: Object.fromEntries(rows.map((r) => [r.key, r.value])), error: null });
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        setFetched({ values: {}, error: error instanceof Error ? error.message : String(error) });
      });
    return () => {
      cancelled = true;
    };
  }, [tick]);

  const refresh = useCallback(() => setTick((n) => n + 1), []);
  const save = useCallback(
    async (key: string, value: unknown) => {
      await apiClient.put<Setting>(`/settings/${encodeURIComponent(key)}`, { value });
      refresh();
    },
    [refresh],
  );

  return useMemo(
    () => ({
      values: fetched?.values ?? {},
      loading: fetched === null,
      error: fetched?.error ?? null,
      refresh,
      save,
    }),
    [fetched, refresh, save],
  );
}

/** 한 종류의 일괄 추가 접두어 기본값 — 아직 안 왔거나 없으면 `undefined`. */
export function useBatchPrefix(kind: BatchKind): string | undefined {
  const { values } = useSettings();
  const value = values[BATCH_KEY[kind]];
  return typeof value === 'string' ? value : undefined;
}

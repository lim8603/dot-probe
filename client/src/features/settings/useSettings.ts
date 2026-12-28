import { useCallback, useEffect, useMemo, useState } from 'react';
import { apiClient } from '../../api/client';
import type { components } from '../../api/types';

export type Setting = components['schemas']['Setting'];

/** The accepted range and default of the settings that carry one, by key. */
export type SettingRanges = Record<string, components['schemas']['SettingRange']>;

/** Keys matching the server's `entities::settings::KNOWN`; the server answers 404 for any other key. */
export const SETTING_KEYS = {
  batchPrefixRobot: 'batch.default_prefix.robot',
  batchPrefixEquipment: 'batch.default_prefix.equipment',
  batchPrefixPayload: 'batch.default_prefix.payload',
  /** Ratio for the `chargers_enough` promotion gate check (0..=1). */
  gateChargerRatio: 'gate.charger_ratio',
  /** What another server's scan shows for a host enrolled here. */
  serverName: 'server.name',
  /** `ntp` or `self`: what the server's host keeps time by (ADR-080). */
  clockSource: 'clock.source',
  /** The site NTP servers followed when the source is `ntp`. */
  clockNtpServers: 'clock.ntp_servers',
  /** Host clock offset, ms, at which a host reads as a warning, and as an error. */
  clockWarnMs: 'clock.warn_ms',
  clockErrorMs: 'clock.error_ms',
  /** Failed sign-ins in a row that lock an account, and how long it then stays locked. */
  authMaxFailedLogins: 'auth.max_failed_logins',
  authLockSecs: 'auth.lock_duration_secs',
  /** How often a sign-in is checked again, and how long one lasts unused. */
  authAccessSecs: 'auth.access_ttl_secs',
  authRefreshSecs: 'auth.refresh_ttl_secs',
} as const;

export type BatchKind = 'robot' | 'equipment' | 'payload';

const BATCH_KEY: Record<BatchKind, string> = {
  robot: SETTING_KEYS.batchPrefixRobot,
  equipment: SETTING_KEYS.batchPrefixEquipment,
  payload: SETTING_KEYS.batchPrefixPayload,
};

export interface SettingsLookup {
  /** Key to value; empty until loaded. */
  values: Record<string, unknown>;
  ranges: SettingRanges;
  loading: boolean;
  error: string | null;
  refresh: () => void;
  /** `PUT /settings/{key}`, administrator and above. Reloads the list after saving. */
  save: (key: string, value: unknown) => Promise<void>;
}

/**
 * Solution server-wide settings.
 *
 * The values are one server-wide set (`solution_settings`), not per-screen state. The
 * batch-create dialogs pre-fill their prefix defaults from here; a person can edit them,
 * and on paths with no person (the API) the server applies the same values.
 */
export function useSettings(): SettingsLookup {
  const [fetched, setFetched] = useState<{ values: Record<string, unknown>; ranges: SettingRanges; error: string | null } | null>(null);
  const [tick, setTick] = useState(0);

  useEffect(() => {
    let cancelled = false;
    apiClient
      .get<Setting[]>('/settings')
      .then((rows) => {
        if (cancelled) return;
        setFetched({
          values: Object.fromEntries(rows.map((r) => [r.key, r.value])),
          ranges: Object.fromEntries(rows.flatMap((r) => (r.range ? [[r.key, r.range]] : []))),
          error: null,
        });
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        setFetched({ values: {}, ranges: {}, error: error instanceof Error ? error.message : String(error) });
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
      ranges: fetched?.ranges ?? {},
      loading: fetched === null,
      error: fetched?.error ?? null,
      refresh,
      save,
    }),
    [fetched, refresh, save],
  );
}

/** Batch-create prefix default for one kind; `undefined` while loading or when unset. */
export function useBatchPrefix(kind: BatchKind): string | undefined {
  const { values } = useSettings();
  const value = values[BATCH_KEY[kind]];
  return typeof value === 'string' ? value : undefined;
}

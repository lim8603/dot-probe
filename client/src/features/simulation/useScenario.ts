import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import type { components } from '../../api/generated';
import type { EveryField } from '../../api/everyField';
import type { JobSettings } from './jobSettings';

export type SimulationJob = components['schemas']['SimulationJob'];
export type SimulationReservation = components['schemas']['SimulationReservation'];
/** Every field named: a reservation is replaced whole. */
export type UpsertReservation = EveryField<components['schemas']['UpsertSimulationReservation']>;
type UpdateJob = EveryField<components['schemas']['UpdateSimulationJob']>;

/**
 * A stored row as its own save body. PUT replaces the whole row, so a change to one field sends
 * every other field back as it was, `extra_json` included, which no screen edits; leaving one out
 * would delete it. `position: null` keeps the row where it is.
 */
export function bodyOf(row: SimulationReservation): UpsertReservation {
  return {
    name: row.name,
    origin: row.origin,
    destination: row.destination,
    payload_type: row.payload_type,
    period_secs: row.period_secs,
    jitter_secs: row.jitter_secs,
    priority: row.priority,
    paused: row.paused,
    limit: row.limit ?? null,
    extra_json: row.extra_json ?? null,
    steps: row.steps ?? [],
    position: null,
  };
}

export interface ScenarioState {
  /** Active job of the bound solution; the first row added creates one when absent. */
  job: SimulationJob | null;
  /** Reservation rows of the active job in publish order (the `/state` `schedules` order contract). */
  rows: SimulationReservation[];
  loading: boolean;
  /** Last mutation or fetch failure; the screen shows it as text. */
  error: string | null;
  addRow: (body: UpsertReservation) => Promise<boolean>;
  updateRow: (row: SimulationReservation, body: UpsertReservation) => Promise<boolean>;
  removeRow: (row: SimulationReservation) => Promise<boolean>;
  /** Changes the scenario's own settings; every other value goes back as it was. */
  updateJob: (settings: JobSettings) => Promise<boolean>;
}

/**
 * Reservation edit store. The Solution DB is the source of truth; on save the server pushes
 * it with `SyncSimulation`, and it applies from the next publish decision (ADR-043).
 *
 * This is a separate fetch from the `/state` poll (run facts): editing needs each row's
 * id and version (If-Match), which only Solution knows, not order-sim. It refetches after
 * each mutation; the `/state` poll shows the push landing on its own.
 */
export function useScenario(solutionId: string | undefined): ScenarioState {
  const { t } = useTranslation('simulation');
  const [job, setJob] = useState<SimulationJob | null>(null);
  const [rows, setRows] = useState<SimulationReservation[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // Keeps responses that arrive after unmount or a solution switch from drawing a stale screen.
  const epoch = useRef(0);

  const reload = useCallback(async () => {
    if (!solutionId) {
      setJob(null);
      setRows([]);
      return;
    }
    const at = ++epoch.current;
    setLoading(true);
    try {
      const jobs = await fetchAllPages<SimulationJob>('/simulation-jobs', {
        filters: { solution_id: solutionId },
      });
      const active = jobs.find((j) => j.active) ?? null;
      const list = active
        ? await apiClient.get<SimulationReservation[]>(
            `/simulation-jobs/${active.id}/reservations`,
          )
        : [];
      if (epoch.current !== at) return;
      setJob(active);
      setRows(list);
      setError(null);
    } catch (e) {
      if (epoch.current !== at) return;
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      if (epoch.current === at) setLoading(false);
    }
  }, [solutionId]);

  useEffect(() => {
    void reload();
  }, [reload]);

  /**
   * One mutation: run, refetch, and report errors as text. Returns success so a dialog can
   * decide whether to close.
   */
  const mutate = useCallback(
    async (run: () => Promise<unknown>) => {
      try {
        await run();
        setError(null);
        await reload();
        return true;
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
        return false;
      }
    },
    [reload],
  );

  const addRow = useCallback(
    (body: UpsertReservation) =>
      mutate(async () => {
        let target = job;
        if (!target && solutionId) {
          // First row of a solution without a scenario: create the job and activate it. Only the
          // active job is pushed (ADR-043), so creating it alone would leave the edit going nowhere.
          // The name is stored, so it stays in the creator's language.
          target = await apiClient.post<SimulationJob>('/simulation-jobs', {
            solution_id: solutionId,
            name: t('schedules.defaultJobName'),
          });
          await apiClient.post(`/simulation-jobs/${target.id}/activate`);
        }
        if (!target) throw new Error('no bound solution');
        await apiClient.post(`/simulation-jobs/${target.id}/reservations`, body);
      }),
    [mutate, job, solutionId, t],
  );

  const updateRow = useCallback(
    (row: SimulationReservation, body: UpsertReservation) =>
      mutate(() =>
        apiClient.put(`/simulation-reservations/${row.id}`, body, {
          ifMatch: `"${row.version}"`,
        }),
      ),
    [mutate],
  );

  const removeRow = useCallback(
    (row: SimulationReservation) =>
      mutate(() =>
        apiClient.del(`/simulation-reservations/${row.id}`, {
          ifMatch: `"${row.version}"`,
        }),
      ),
    [mutate],
  );

  const updateJob = useCallback(
    (settings: JobSettings) =>
      mutate(async () => {
        if (!job) throw new Error('no scenario');
        const body: UpdateJob = {
          name: job.name,
          rate: job.rate,
          seed: settings.seed,
          cancel_rate: settings.cancel_rate,
          cancel_destination: settings.cancel_destination ?? null,
          first_firing: settings.first_firing ?? null,
        };
        await apiClient.put(`/simulation-jobs/${job.id}`, body, { ifMatch: `"${job.version}"` });
      }),
    [mutate, job],
  );

  return { job, rows, loading, error, addRow, updateRow, removeRow, updateJob };
}

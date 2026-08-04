import { useCallback, useEffect, useRef, useState } from 'react';
import { apiClient } from '../../api/client';
import type { components } from '../../api/generated';

export type SimulationJob = components['schemas']['SimulationJob'];
export type SimulationReservation = components['schemas']['SimulationReservation'];
export type UpsertReservation = components['schemas']['UpsertSimulationReservation'];

/** 시나리오가 아직 없을 때 첫 「행 추가」가 만드는 잡의 이름. */
const DEFAULT_JOB_NAME = '기본 시나리오';

export interface ScenarioState {
  /** 결속 솔루션의 활성 잡 — 없으면 첫 행 추가가 만든다. */
  job: SimulationJob | null;
  /** 활성 잡의 예약 행, 발행 순서대로 (= `/state` `schedules` 의 순서 계약). */
  rows: SimulationReservation[];
  loading: boolean;
  /** 마지막 변이/조회 실패 — 화면이 글로 말한다. */
  error: string | null;
  addRow: (body: UpsertReservation) => Promise<boolean>;
  updateRow: (row: SimulationReservation, body: UpsertReservation) => Promise<boolean>;
  removeRow: (row: SimulationReservation) => Promise<boolean>;
}

/**
 * 예약 편집 스토어 (TASK-158 ③) — Solution DB 가 SSOT 이고, 저장은 서버가
 * `SyncSimulation` 으로 밀어 **다음 발행 판정부터** 선다(ADR-043).
 *
 * `/state` 폴링(실행 사실)과 별개의 조회다: 이쪽은 행의 **id 와 version**
 * (If-Match)을 알아야 하고, 그것은 order-sim 이 아니라 Solution 만 안다.
 * 변이 뒤에는 재조회한다 — push 반영은 `/state` 폴링이 스스로 보여 준다.
 */
export function useScenario(solutionId: string | undefined): ScenarioState {
  const [job, setJob] = useState<SimulationJob | null>(null);
  const [rows, setRows] = useState<SimulationReservation[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // 언마운트/솔루션 전환 뒤 도착한 응답이 낡은 화면을 그리지 않게.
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
      const page = await apiClient.get<{ items: SimulationJob[] }>(
        `/simulation-jobs?filter[solution_id]=${solutionId}&page_size=100`,
      );
      const active = page.items.find((j) => j.active) ?? null;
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

  /** 변이 한 번 = 실행 + 재조회 + 오류를 글로. 성공 여부를 돌려 다이얼로그가 닫을지 정한다. */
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
          // 시나리오가 없는 솔루션의 첫 행: 잡을 만들고 활성화까지 — 활성 잡만
          // push 대상이므로(ADR-043), 만들기만 하면 편집이 어디에도 닿지 않는다.
          target = await apiClient.post<SimulationJob>('/simulation-jobs', {
            solution_id: solutionId,
            name: DEFAULT_JOB_NAME,
          });
          await apiClient.post(`/simulation-jobs/${target.id}/activate`);
        }
        if (!target) throw new Error('no bound solution');
        await apiClient.post(`/simulation-jobs/${target.id}/reservations`, body);
      }),
    [mutate, job, solutionId],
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

  return { job, rows, loading, error, addRow, updateRow, removeRow };
}

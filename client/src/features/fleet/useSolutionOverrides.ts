/**
 * 라이브 솔루션의 운영 오버라이드 — 「지금 무엇이 꺼져 있는가」 (ADR-068).
 *
 * `enabled` 는 두 층으로 산다. **설계값**은 오버레이에 실려 승격할 때만 바뀌고,
 * **운영 오버라이드**는 관제 맵에서 걸어 즉시 듣는다. 실효값은
 * [`effectiveEnabled`] 한 곳이 정한다.
 *
 * 목록이 아니라 **상태**라서 `useCrudResource`(페이징 · 필터 전제)와 형태가
 * 어긋난다 — `useOverlayDocument` 와 같은 판단으로 `apiClient` 를 직접 쓴다.
 *
 * 쓰기는 낙관적 갱신을 하지 않는다. 서버가 돌려준 행을 그대로 담는 이유는 그
 * 행이 **누가 · 언제**를 들고 오기 때문이고(「지금 꺼진 것」 목록이 그것을 읽는다),
 * 서버가 관제에 통지하는 것도 그 쓰기가 커밋된 뒤이기 때문이다.
 */
import { useCallback, useEffect, useMemo, useState } from 'react';

import { apiClient } from '../../api/client';
import type { components } from '../../api/generated';

export type SolutionOverride = components['schemas']['SolutionOverride'];

/**
 * 오버라이드가 가리킬 수 있는 여섯 (ADR-068 결정 3). 서버 CHECK 제약 · REST 경로 ·
 * Fleet 이 같은 여섯 문자열을 쓴다.
 */
export const OVERRIDE_KINDS = ['zone', 'node', 'link', 'port', 'equipment', 'robot'] as const;
export type OverrideKind = (typeof OVERRIDE_KINDS)[number];

/**
 * 종류와 id 를 한 키로 — 영역과 노드가 같은 id 를 써도 섞이지 않는다.
 *
 * 콜론으로 가르는 것이 안전한 이유는 종류가 여섯 낱말로 고정돼 있어서다. 앞
 * 토막이 늘 어휘 안의 낱말이므로 **첫 콜론이 언제나 구분자**이고, id 에 콜론이
 * 있어도 다른 (종류, id) 짝과 같은 키가 되지 않는다.
 */
const keyOf = (kind: OverrideKind, objectId: string): string => `${kind}:${objectId}`;

/** 오버라이드를 조회하기 쉬운 꼴로 — 목록은 순서를 들고, 이 맵은 판정을 든다. */
export type OverrideMap = ReadonlyMap<string, SolutionOverride>;

export function toOverrideMap(rows: readonly SolutionOverride[]): OverrideMap {
  const map = new Map<string, SolutionOverride>();
  for (const row of rows) {
    // 서버가 모르는 종류를 보낼 일은 없지만, 보내더라도 그 행만 버린다 —
    // 한 행 때문에 목록 전체를 못 읽으면 전방 호환 확장이 장애가 된다
    // (Fleet `OverrideKind::parse` 와 같은 규율).
    if ((OVERRIDE_KINDS as readonly string[]).includes(row.kind)) {
      map.set(keyOf(row.kind as OverrideKind, row.object_id), row);
    }
  }
  return map;
}

/**
 * 실효 「사용」 — **오버라이드가 있으면 그것, 없으면 설계값**.
 *
 * 서버 `servers/fleet/src/overrides.rs` 의 `Overrides::effective` 와 같은 한 문장
 * 이다. 로봇은 설계층이 없으므로(결정 3) `design` 에 `true` 를 주면 된다.
 */
export function effectiveEnabled(
  overrides: OverrideMap,
  kind: OverrideKind,
  objectId: string,
  design: boolean,
): boolean {
  return overrides.get(keyOf(kind, objectId))?.enabled ?? design;
}

/** 이 객체의 쓰기가 도는 중인가 — 토글 하나만 잠그기 위한 조회. */
export function isOverridePending(
  pending: ReadonlySet<string>,
  kind: OverrideKind,
  objectId: string,
): boolean {
  return pending.has(keyOf(kind, objectId));
}

/** 이 객체에 걸린 오버라이드 행 — 팝업이 사유 · 누가 · 언제를 읽는다. */
export function overrideOf(
  overrides: OverrideMap,
  kind: OverrideKind,
  objectId: string,
): SolutionOverride | undefined {
  return overrides.get(keyOf(kind, objectId));
}

export interface SolutionOverridesState {
  /** 서버가 준 순서 그대로(최근 변경 먼저) — 「지금 꺼진 것」 목록이 이것을 그린다. */
  rows: readonly SolutionOverride[];
  /** 판정용 조회 꼴. */
  map: OverrideMap;
  /** 지금 꺼져 있는 것의 수 — 배지가 세는 값(되살린 오버라이드는 빼고 센다). */
  offCount: number;
  loading: boolean;
  loadError: string | null;
  /** 쓰기가 도는 중인 객체 키 — 그 토글만 비활성으로 둔다. */
  pending: ReadonlySet<string>;
  /** 마지막 쓰기 실패 사유. 다음 쓰기 시도에서 비워진다. */
  writeError: string | null;
  /** 오버라이드를 걸거나 바꾼다. */
  set: (kind: OverrideKind, objectId: string, enabled: boolean, reason?: string) => Promise<boolean>;
  /** 오버라이드를 지운다 = 설계값으로 되돌린다(별도 동사가 없는 이유). */
  clear: (kind: OverrideKind, objectId: string) => Promise<boolean>;
  reload: () => Promise<void>;
}

export function useSolutionOverrides(solutionId: string | undefined): SolutionOverridesState {
  const [rows, setRows] = useState<readonly SolutionOverride[]>([]);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [pending, setPending] = useState<ReadonlySet<string>>(new Set());
  const [writeError, setWriteError] = useState<string | null>(null);

  const fetchRows = useCallback(
    async (signal?: AbortSignal) => {
      if (!solutionId) {
        setRows([]);
        return;
      }
      setLoading(true);
      setLoadError(null);
      try {
        const data = await apiClient.get<SolutionOverride[]>(
          `/solutions/${solutionId}/overrides`,
          { signal },
        );
        setRows(Array.isArray(data) ? data : []);
      } catch (e) {
        if (signal?.aborted) return;
        setLoadError(e instanceof Error ? e.message : String(e));
      } finally {
        if (!signal?.aborted) setLoading(false);
      }
    },
    [solutionId],
  );

  useEffect(() => {
    const controller = new AbortController();
    void fetchRows(controller.signal);
    return () => controller.abort();
  }, [fetchRows]);

  /** 쓰기 하나를 감싼다 — 그 객체만 잠그고, 끝나면 서버가 준 판으로 갈아탄다. */
  const write = useCallback(
    async (kind: OverrideKind, objectId: string, run: () => Promise<void>): Promise<boolean> => {
      if (!solutionId) return false;
      const key = keyOf(kind, objectId);
      setWriteError(null);
      setPending((current) => new Set(current).add(key));
      try {
        await run();
        // 통째로 다시 읽는다. 행 하나를 손으로 끼워 넣으면 「누가 · 언제」와
        // 서버 정렬(최근 변경 먼저)을 이 층이 흉내 내야 한다.
        await fetchRows();
        return true;
      } catch (e) {
        setWriteError(e instanceof Error ? e.message : String(e));
        return false;
      } finally {
        setPending((current) => {
          const next = new Set(current);
          next.delete(key);
          return next;
        });
      }
    },
    [solutionId, fetchRows],
  );

  const set = useCallback(
    (kind: OverrideKind, objectId: string, enabled: boolean, reason?: string) =>
      write(kind, objectId, async () => {
        const trimmed = reason?.trim();
        await apiClient.put(
          `/solutions/${solutionId}/overrides/${kind}/${encodeURIComponent(objectId)}`,
          { enabled, reason: trimmed ? trimmed : null },
        );
      }),
    [solutionId, write],
  );

  const clear = useCallback(
    (kind: OverrideKind, objectId: string) =>
      write(kind, objectId, async () => {
        await apiClient.del(
          `/solutions/${solutionId}/overrides/${kind}/${encodeURIComponent(objectId)}`,
        );
      }),
    [solutionId, write],
  );

  const map = useMemo(() => toOverrideMap(rows), [rows]);
  // 배지는 **꺼진 것**을 센다. 오버라이드는 끄기 전용이 아니어서(결정 1) 설계값이
  // 꺼진 객체를 되살린 행도 이 목록에 있고, 그것을 세면 「지금 꺼진 것 1」이
  // 켜 둔 것을 가리키게 된다.
  const offCount = useMemo(() => rows.filter((r) => !r.enabled).length, [rows]);

  return {
    rows,
    map,
    offCount,
    loading,
    loadError,
    pending,
    writeError,
    set,
    clear,
    reload: useCallback(() => fetchRows(), [fetchRows]),
  };
}

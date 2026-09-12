import { useCallback, useEffect, useState } from 'react';
import { apiClient } from '../../api/client';
import type { components } from '../../api/types';

export type OrganizationReferences = components['schemas']['OrganizationReferences'];

/** 통계 카드 · 삭제 거부 목록의 표시 순서 (서버 응답 순서에 의존하지 않는다). */
export const ORGANIZATION_ENTITIES = [
  'users',
  'maps',
  'robot_instances',
  'payload_instances',
  'equipments',
  'protocols',
  'work_instruction_packs',
  'job_templates',
  'solutions',
  'sw_instances',
] as const;

export type OrganizationEntity = (typeof ORGANIZATION_ENTITIES)[number];

/** 조직 상세가 여는 목록 경로 — 카드/참조 행에서 그 화면으로 데려간다. */
export const ORGANIZATION_ENTITY_ROUTE: Record<OrganizationEntity, string> = {
  users: '/master/users',
  protocols: '/master/protocols',
  maps: '/master/backgrounds',
  robot_instances: '/master/robots',
  payload_instances: '/master/payloads',
  equipments: '/master/equipments',
  work_instruction_packs: '/master/work-instructions',
  job_templates: '/master/job-templates',
  solutions: '/solutions',
  sw_instances: '/master/sw-packages',
};

export interface OrganizationReferencesState {
  /** 엔티티 → 참조 수. 서버가 0 도 함께 주므로 빠진 키는 "못 셌다"를 뜻한다. */
  counts: Map<string, number>;
  total: number;
  loading: boolean;
  error: string | null;
  refresh: () => void;
}

interface Fetched {
  organizationId: string;
  refs: OrganizationReferences | null;
  error: string | null;
}

/**
 * 한 조직을 참조하는 데이터 수 (ADR-030).
 *
 * **선택된 조직 하나**에 대해서만 묻는다. 목록 컬럼으로 만들면 페이지의 행마다
 * 여덟 개 집계가 돌기 때문에, 이 값은 상세 패널과 삭제 확인 경로 전용이다.
 *
 * 결과에 대상 id 를 함께 담고 렌더에서 대조한다 — 조직을 바꾼 직후 직전 조직의
 * 숫자가 잠깐 붙어 새 조직의 값처럼 읽히는 것을 막는다(`useMapVersions` 규율).
 */
export function useOrganizationReferences(
  organizationId: string | null | undefined,
): OrganizationReferencesState {
  const [fetched, setFetched] = useState<Fetched | null>(null);
  const [reloadToken, setReloadToken] = useState(0);

  useEffect(() => {
    if (!organizationId) return undefined;
    let cancelled = false;
    void apiClient
      .get<OrganizationReferences>(`/organizations/${organizationId}/references`)
      .then((refs) => {
        if (!cancelled) setFetched({ organizationId, refs, error: null });
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setFetched({
            organizationId,
            refs: null,
            error: err instanceof Error ? err.message : String(err),
          });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [organizationId, reloadToken]);

  const current =
    organizationId && fetched?.organizationId === organizationId ? fetched : null;

  return {
    counts: new Map((current?.refs?.counts ?? []).map((c) => [c.entity, c.count])),
    total: current?.refs?.total ?? 0,
    loading: !!organizationId && !current,
    error: current?.error ?? null,
    refresh: useCallback(() => {
      setFetched(null);
      setReloadToken((n) => n + 1);
    }, []),
  };
}

/**
 * 한 조직의 참조 수를 **명령형으로** 한 번 읽는다.
 *
 * 삭제 버튼을 누른 순간에만 필요하고, 그 답이 확인 다이얼로그를 띄울지 거부
 * 화면을 띄울지를 가른다 — 구독으로 두면 이미 늦다.
 */
export async function fetchOrganizationReferences(
  organizationId: string,
): Promise<OrganizationReferences> {
  return apiClient.get<OrganizationReferences>(`/organizations/${organizationId}/references`);
}

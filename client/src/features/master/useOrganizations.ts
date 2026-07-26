import { useCallback, useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { apiClient, buildPageQuery } from '../../api/client';
import type { components, Paged } from '../../api/types';

export type Organization = components['schemas']['Organization'];

/** 조직 선택기·라벨 해석이 한 번에 읽어 오는 상한. */
const LOOKUP_PAGE_SIZE = 200;

interface Fetched {
  organizations: Organization[];
  total: number;
  error: string | null;
}

export interface OrganizationsLookup {
  /** 이름 오름차순 전체 조직(비활성 포함). */
  organizations: Organization[];
  /** id → 조직. 목록/상세에서 라벨을 그릴 때 쓴다. */
  byId: Map<string, Organization>;
  loading: boolean;
  error: string | null;
  /** 서버 total 이 상한을 넘어 목록이 잘렸는지. */
  truncated: boolean;
  refresh: () => void;
}

/**
 * 조직 라벨 조회 훅 (ADR-030).
 *
 * 조직은 **필터·표시용 라벨**이므로 화면마다 개별 조회하지 않고 한 벌을 받아
 * 재사용한다. 비활성 조직도 함께 받는 이유는 **이미 붙어 있는 라벨을 그려야**
 * 하기 때문이다 — 활성만 받으면 은퇴한 조직을 단 데이터가 화면에서 "미지정"으로
 * 보이고, 그건 값이 없는 것과 구분되지 않는다. 새 참조를 막는 것은 선택기 쪽
 * 필터([[activeOrganizations]])가 한다.
 *
 * `loading` 은 상태가 아니라 **파생**이다(`useMapVersions` 와 같은 관용구):
 * 별도 플래그를 두면 응답과 플래그가 서로 다른 순간을 가리키는 창이 생긴다.
 */
export function useOrganizations(): OrganizationsLookup {
  const [fetched, setFetched] = useState<Fetched | null>(null);
  const [reloadToken, setReloadToken] = useState(0);

  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<Paged<Organization>>(
        `/organizations${buildPageQuery({ page: 0, pageSize: LOOKUP_PAGE_SIZE, sort: 'name:asc' })}`,
      )
      .then((page) => {
        if (!cancelled) {
          setFetched({ organizations: page.items, total: page.total, error: null });
        }
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setFetched({
            organizations: [],
            total: 0,
            error: err instanceof Error ? err.message : String(err),
          });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [reloadToken]);

  const refresh = useCallback(() => {
    setFetched(null);
    setReloadToken((token) => token + 1);
  }, []);

  const organizations = fetched?.organizations ?? [];
  return {
    organizations,
    byId: new Map(organizations.map((o) => [o.id, o])),
    loading: !fetched,
    error: fetched?.error ?? null,
    truncated: fetched ? fetched.organizations.length < fetched.total : false,
    refresh,
  };
}

/**
 * 새 참조를 받을 수 있는 조직만 (`state === 'Active'`).
 *
 * `current` 는 예외로 남긴다: 이미 비활성 조직이 붙은 데이터를 편집할 때 그
 * 조직이 선택지에서 사라지면, 저장 순간 사용자가 의도하지 않은 **라벨 제거**가
 * 일어난다. 은퇴는 새 지정을 막는 것이지 기존 값을 지우는 것이 아니다.
 */
export function activeOrganizations(
  organizations: Organization[],
  current?: string | null,
): Organization[] {
  return organizations.filter((o) => o.state === 'Active' || o.id === current);
}

/**
 * 조직 id → 표시 문구 해석기.
 *
 * 값이 없으면 빈칸이 아니라 "미지정"이다 — 빈칸은 "아직 안 정함"과 "불러오지
 * 못함"을 구분해 주지 않는다. 알 수 없는 id(페이지 상한 밖 등)도 **그 사실을
 * 말한다**: 조용히 미지정으로 접으면 라벨이 붙어 있는데 없는 것처럼 보인다.
 */
export function useOrganizationLabel(
  byId: Map<string, Organization>,
): (id: string | null | undefined) => string {
  const { t } = useTranslation('solution');
  return (id) => {
    if (!id) return t('organizations.field.unassigned');
    return byId.get(id)?.name ?? t('organizations.field.unknown');
  };
}

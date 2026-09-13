/**
 * 규약(직접 통신 프로파일) 공용 — 타입 · 어휘 · 카탈로그 훅 (ADR-063).
 *
 * 카탈로그 = **표준 템플릿(시스템 제공) + 한 조직의 규약**. 편집기의 설비 카드와
 * 솔루션 상세의 「규약 핀」 행이 같은 목록을 읽는다 — 다른 조직의 규약은 이
 * 솔루션에 없는 것과 같으므로(서버가 422 로 거절) 애초에 보여 주지 않는다.
 */
import { useEffect, useState } from 'react';

import { apiClient, buildPageQuery } from '../../api/client';
import { type components, type Paged } from '../../api/types';

export type Protocol = components['schemas']['Protocol'];
export type ProtocolReference = components['schemas']['ProtocolReference'];
export type ProtocolBody = components['schemas']['ProtocolBody'];
export type ProtocolStage = components['schemas']['Stage'];
export type ProtocolBranch = components['schemas']['Branch'];
export type ProtocolSignal = components['schemas']['Signal'];

export const PROTOCOL_MEDIA = ['IR', 'RF'] as const;
export const PROTOCOL_TEMPLATES = ['transfer', 'load', 'door', 'charger', 'custom'] as const;
export const SIGNAL_BEHAVIORS = ['LEVEL_HOLD', 'REQ', 'STATE_MIRROR', 'FAULT', 'DONT_CARE'] as const;

export const EMPTY_PROTOCOL_BODY: ProtocolBody = {
  signals: { robot_to_equipment: [], equipment_to_robot: [] },
  stages: [],
};

const cloneStages = (stages: ProtocolStage[]): ProtocolStage[] =>
  stages.map((st) => ({ ...st, expect: [...st.expect], output: [...st.output] }));

/**
 * 깊은 복사 — 템플릿 본문을 폼 상태로 가져올 때 원본을 건드리지 않는다.
 *
 * **갈래도 본문의 일부다**(ADR-063 Amendment 1 결정 13). 빠뜨리면 양방향 규약을 템플릿으로
 * 삼는 순간 갈래가 조용히 사라진다 — 폼이 못 보는 값을 저장이 날리는 그 계열이다.
 */
export function cloneBody(body: ProtocolBody): ProtocolBody {
  return {
    signals: {
      robot_to_equipment: body.signals.robot_to_equipment.map((s) => ({ ...s })),
      equipment_to_robot: body.signals.equipment_to_robot.map((s) => ({ ...s })),
    },
    stages: cloneStages(body.stages),
    ...(body.branches
      ? { branches: body.branches.map((b) => ({ ...b, when: [...b.when], stages: cloneStages(b.stages) })) }
      : {}),
  };
}

export interface ProtocolCatalog {
  protocols: Protocol[];
  loading: boolean;
}

async function fetchPage(filters: Record<string, string>): Promise<Protocol[]> {
  const paged = await apiClient.get<Paged<Protocol>>(
    `/protocols${buildPageQuery({ page: 0, pageSize: 100, filters })}`,
  );
  return paged.items;
}

/**
 * 표준 템플릿 + `organizationId` 조직의 규약. 조직이 없으면 표준 템플릿만 —
 * 조직 없는 솔루션이 참조할 수 있는 것도 그것뿐이다.
 */
export function useProtocolCatalog(organizationId: string | null | undefined): ProtocolCatalog {
  const key = organizationId ?? '';
  const [state, setState] = useState<{ protocols: Protocol[]; loadedFor: string | null }>({
    protocols: [],
    loadedFor: null,
  });

  useEffect(() => {
    let cancelled = false;
    const requests = [fetchPage({ is_system: 'true' })];
    if (key) requests.push(fetchPage({ organization_id: key }));
    void Promise.all(requests)
      .then((pages) => {
        if (cancelled) return;
        const seen = new Set<string>();
        const merged = pages.flat().filter((p) => {
          if (seen.has(p.id)) return false;
          seen.add(p.id);
          return true;
        });
        setState({ protocols: merged, loadedFor: key });
      })
      .catch(() => {
        if (!cancelled) setState((prev) => ({ ...prev, loadedFor: key }));
      });
    return () => {
      cancelled = true;
    };
  }, [key]);

  return { protocols: state.protocols, loading: state.loadedFor !== key };
}

export interface ProtocolReferences {
  references: ProtocolReference[];
  loading: boolean;
}

/**
 * `GET /protocols/{id}/pins` — 이 규약을 참조하는 솔루션(라이브 먼저). 상세 카드의
 * 「참조 솔루션」 표와, 저장 시 버전 안내("라이브 n건이 v{head} 를 핀하고 있어 …")의
 * 원천이다. `protocolId` 가 없으면 빈 목록.
 */
export function useProtocolReferences(protocolId: string | null | undefined): ProtocolReferences {
  const key = protocolId ?? '';
  const [state, setState] = useState<{ references: ProtocolReference[]; loadedFor: string | null }>({
    references: [],
    loadedFor: '',
  });

  useEffect(() => {
    if (!key) return undefined;
    let cancelled = false;
    void apiClient
      .get<ProtocolReference[]>(`/protocols/${key}/pins`)
      .then((references) => {
        if (!cancelled) setState({ references, loadedFor: key });
      })
      .catch(() => {
        if (!cancelled) setState({ references: [], loadedFor: key });
      });
    return () => {
      cancelled = true;
    };
  }, [key]);

  // 키가 없으면 빈 목록(요청 없음) · 키가 바뀌면 이전 목록을 보이지 않는다.
  const current = key !== '' && state.loadedFor === key;
  return { references: current ? state.references : [], loading: key !== '' && !current };
}

/** 초안 아닌 솔루션이 `head` 를 핀한 수 — 이 값이 0 이 아니면 저장이 새 버전을 만든다. */
export function headPinnedBy(references: ProtocolReference[], head: number): number {
  return references.filter((r) => r.lifecycle !== 'draft' && r.version === head).length;
}

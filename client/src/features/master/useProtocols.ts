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
export type ProtocolBody = components['schemas']['ProtocolBody'];
export type ProtocolStage = components['schemas']['Stage'];
export type ProtocolSignal = components['schemas']['Signal'];

export const PROTOCOL_MEDIA = ['IR', 'RF'] as const;
export const PROTOCOL_TEMPLATES = ['transfer', 'load', 'door', 'charger', 'custom'] as const;
export const SIGNAL_BEHAVIORS = ['LEVEL_HOLD', 'REQ', 'STATE_MIRROR', 'FAULT', 'DONT_CARE'] as const;

export const EMPTY_PROTOCOL_BODY: ProtocolBody = {
  signals: { robot_to_equipment: [], equipment_to_robot: [] },
  stages: [],
};

/** 깊은 복사 — 템플릿 본문을 폼 상태로 가져올 때 원본을 건드리지 않는다. */
export function cloneBody(body: ProtocolBody): ProtocolBody {
  return {
    signals: {
      robot_to_equipment: body.signals.robot_to_equipment.map((s) => ({ ...s })),
      equipment_to_robot: body.signals.equipment_to_robot.map((s) => ({ ...s })),
    },
    stages: body.stages.map((st) => ({ ...st, expect: [...st.expect], output: [...st.output] })),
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

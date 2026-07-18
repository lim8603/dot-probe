/**
 * 장비 타입 이름 목록 — 편집기 장비 배치 도구의 타입 셀렉트용.
 *
 * SSOT 는 서버(`GET /equipment-types`, 058C)다. EquipmentsView 와 같은
 * 세션당 1회 캐시 관용구를 쓰되, 편집기는 스키마가 필요 없어 이름만 뽑는다.
 * 요청 실패 시 domain_model §3.7 스냅샷 폴백 — 목록 밖 저장값도 원문
 * 유지하므로(058C 규칙) 폴백이 틀려도 데이터는 안 상한다.
 */
import { useEffect, useState } from 'react';

import { apiClient } from '../../api/client';
import { type components } from '../../api/types';

type EquipmentTypeDef = components['schemas']['EquipmentTypeDef'];

const FALLBACK_EQUIPMENT_TYPES = [
  'Charger',
  'SwapStation',
  'Shutter',
  'Door',
  'Conveyor',
  'Elevator',
  'Workstation',
];

let namesPromise: Promise<string[]> | null = null;
function fetchNames(): Promise<string[]> {
  namesPromise ??= apiClient
    .get<EquipmentTypeDef[]>('/equipment-types')
    .then((defs) => defs.map((d) => d.equipment_type))
    .catch(() => {
      namesPromise = null; // 실패는 캐시하지 않는다 — 다음 마운트에서 재시도.
      return FALLBACK_EQUIPMENT_TYPES;
    });
  return namesPromise;
}

export function useEquipmentTypeNames(): string[] {
  const [names, setNames] = useState<string[]>(FALLBACK_EQUIPMENT_TYPES);
  useEffect(() => {
    let alive = true;
    void fetchNames().then((result) => {
      if (alive && result.length > 0) setNames(result);
    });
    return () => {
      alive = false;
    };
  }, []);
  return names;
}

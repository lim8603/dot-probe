import { useEffect, useState } from 'react';
import { apiClient } from '../../api/client';
import { type components } from '../../api/types';

/**
 * 로봇 종류 일곱 — 서버 `robot_models::ROBOT_KINDS` 의 거울 (디자인 3차 A 4.2 · 0056).
 *
 * 종류가 **계열**을 정하고(서버 `family_of` 와 같은 표), 계열이 인스턴스 칸을 정한다:
 * 이동(AGV · AMR · 지게차형 · 휴머노이드 · 4족 포함)은 **초기 위치 X · Y · θ**, 고정(협동로봇 ·
 * 매니퓰레이터)은 **설치 위치 X · Y · 베이스 방향 θ** + 모델의 작업 반경. 구동방식 목록도
 * 계열이 정한다(D2) — 그 목록은 `/robot-catalog` 가 준다.
 */
export const ROBOT_KINDS = ['agv', 'amr', 'forklift', 'cobot', 'manipulator', 'humanoid', 'quadruped'] as const;
export type RobotKind = (typeof ROBOT_KINDS)[number];
export type RobotFamily = components['schemas']['RobotFamily'];
export type RobotCatalog = components['schemas']['RobotCatalog'];

export function robotKindOf(value: unknown): RobotKind {
  return (ROBOT_KINDS as readonly string[]).includes(String(value)) ? (value as RobotKind) : 'amr';
}

export function familyOf(kind: RobotKind): RobotFamily {
  switch (kind) {
    case 'cobot':
    case 'manipulator':
      return 'fixed';
    case 'humanoid':
      return 'humanoid';
    case 'quadruped':
      return 'quadruped';
    default:
      return 'mobile';
  }
}

/** 고정 계열 — 주행하지 않으므로 초기 위치가 아니라 설치 위치를 든다. */
export function isFixedKind(kind: RobotKind): boolean {
  return familyOf(kind) === 'fixed';
}

const EMPTY_CATALOG: RobotCatalog = { kinds: [], batteries: [], comms: [] };

/** `/robot-catalog` — 종류 · 구동방식 집합 · 배터리 · 통신 목록. 한 번 읽고 든다. */
export function useRobotCatalog(): RobotCatalog {
  const [catalog, setCatalog] = useState<RobotCatalog>(EMPTY_CATALOG);
  useEffect(() => {
    let alive = true;
    void apiClient
      .get<RobotCatalog>('/robot-catalog')
      .then((next) => {
        if (alive) setCatalog(next);
      })
      .catch(() => {
        if (alive) setCatalog(EMPTY_CATALOG);
      });
    return () => {
      alive = false;
    };
  }, []);
  return catalog;
}

/** 종류가 허용하는 구동방식 — 비어 있으면 칸이 잠긴다(고정 계열). */
export function drivesFor(catalog: RobotCatalog, kind: RobotKind): string[] {
  return catalog.kinds.find((k) => k.id === kind)?.drives ?? [];
}

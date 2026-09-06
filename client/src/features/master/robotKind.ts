/**
 * 로봇 종류(계열) — 서버 `robot_models::ROBOT_KINDS` 의 거울 (디자인 A 판단 B).
 *
 * 계열이 인스턴스 칸을 정한다: 이동(휴머노이드 · 4족 포함)은 **초기 위치 X · Y · θ**,
 * 고정은 **설치 위치 X · Y · 베이스 방향 θ** + 모델의 작업 반경. 값의 저장 자리는
 * 같다(`seed_pose`) — 라벨과 뜻만 갈린다.
 */
export const ROBOT_KINDS = ['mobile', 'fixed', 'humanoid', 'quadruped'] as const;
export type RobotKind = (typeof ROBOT_KINDS)[number];

export function robotKindOf(value: unknown): RobotKind {
  return (ROBOT_KINDS as readonly string[]).includes(String(value)) ? (value as RobotKind) : 'mobile';
}

/** 고정 계열 — 주행하지 않으므로 초기 위치가 아니라 설치 위치를 든다. */
export function isFixedKind(kind: RobotKind): boolean {
  return kind === 'fixed';
}

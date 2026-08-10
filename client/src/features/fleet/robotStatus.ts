import type { RobotStatus } from './fleetTypes';

/**
 * 로스터 상태 → 색조. **두 벌로 갈라져 있던 것을 한 벌로 모았다**(TASK-166 ③) —
 * `OperationsPanel` 과 `RobotPopup` 이 같은 표를 각자 들고 있었고, 서열이 넓어질 때
 * 한쪽만 고치면 같은 로봇이 화면마다 다른 색이 된다.
 *
 * ⚠ **운영 모드 4종의 색은 잠정값이다.** Master 결정(D2)은 *"모드가 로스터 최상위이고
 * 화면은 **색**으로 말한다"* 이고, 그 색 규칙은 **시안이 정한다**(TASK-166 ④, 질의는
 * `design-context.md` §🎨). 여기 값은 서버 계약이 넓어진 뒤에도 화면이 **컴파일되고
 * 오작동 없이 뜨도록** 두는 최소값이지 디자인 결정이 아니다.
 *
 * 색조 어휘가 5종뿐이라 「사람 손에 있다」 3종이 지금은 `warning` 하나로 겹친다 —
 * 갈라야 한다는 것이 ④ 가 시안에 물은 것 그 자체다.
 */
export const STATUS_TONE: Record<RobotStatus, 'success' | 'primary' | 'warning' | 'error' | 'disabled'> = {
  Ready: 'success',
  Working: 'primary',
  Charging: 'warning',
  Fault: 'error',
  Offline: 'disabled',
  // 잠정 — ④ 시안 대기
  Manual: 'warning',
  Maintenance: 'warning',
  SemiAutomatic: 'warning',
  Unknown: 'disabled',
};

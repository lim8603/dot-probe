import type { SimSnapshot } from './orderSimTypes';

/**
 * order-sim 읽기 표면 (`GET /state`).
 *
 * 기본값은 러너의 기본 바인딩(`ORDER_SIM_HTTP_ADDR=0.0.0.0:21071`)이다.
 * 오늘 목록에 뜨는 시뮬레이터가 하나뿐인 이유도 여기 있다 — 관제의
 * `VITE_FLEET_WS_URL` 과 같은 형태의 **상수 하나**이고, 여러 줄이 뜨려면
 * Solution↔Fleet 라이프사이클(`InitFleet`, MS-003/008)이 먼저 서야 한다.
 */
export const ORDER_SIM_URL: string =
  import.meta.env.VITE_ORDER_SIM_URL ?? 'http://127.0.0.1:21071';

/**
 * 한 번의 읽기 = 한 스냅샷. 예약·최근 발행·대조를 따로 받으면 그 사이의 시차가
 * 대조 불일치로 보고된다.
 *
 * @throws `orderSim:<status>` — 호출부가 401(토큰)과 그 외를 구분할 수 있게
 * 상태 코드를 싣는다.
 */
export async function fetchSimState(url: string, token: string): Promise<SimSnapshot> {
  const response = await fetch(`${url}/state`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok) {
    throw new Error(`orderSim:${response.status}`);
  }
  return (await response.json()) as SimSnapshot;
}

/** 실행 바가 할 수 있는 것 — 서버 `Control` 과 같은 어휘. */
export type SimControl = 'start' | 'stop' | 'reset';

/**
 * 시작/정지/리셋(제어 API ②-b2, 시안 실행 바).
 *
 * 응답은 **적용됐다는 것만** 말한다(204). 지금 상태가 무엇인지는 이미 폴링 중인
 * `/state` 가 답하므로, 여기서 스냅샷을 돌려주면 같은 사실의 **곧 낡을 사본**이
 * 하나 더 생긴다.
 *
 * @throws `orderSim:<status>` — 403(권한) · 404(모르는 동작) · 그 외.
 */
export async function controlSim(
  url: string,
  token: string,
  action: SimControl,
): Promise<void> {
  const response = await fetch(`${url}/control/${action}`, {
    method: 'POST',
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok) {
    throw new Error(`orderSim:${response.status}`);
  }
}

/**
 * 지목형 취소 — 최근 발행의 한 줄을 골라 물린다(브리프 §2.4.1).
 *
 * **성공이 "취소됐다"는 뜻이 아니다.** 202 는 플릿이 요청을 받았다는 뜻이고,
 * 얼마나 진행됐었는지(`cancel_kind`)는 플릿이 자기 틱에서 판정해 상태 스트림으로
 * 보낸다(ADR-034). 그래서 이 함수는 값을 돌려주지 않는다 — 결과를 말하는 자리는
 * 그 행이다.
 *
 * @throws `orderSim:<status>` — 403(권한)·409(플릿이 안 받음)·502(플릿에 못 닿음)를
 * 호출부가 갈라 말할 수 있게 상태 코드를 싣는다.
 */
export async function cancelSimOrder(
  url: string,
  token: string,
  externalId: string,
): Promise<void> {
  const response = await fetch(`${url}/orders/${encodeURIComponent(externalId)}/cancel`, {
    method: 'POST',
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok) {
    throw new Error(`orderSim:${response.status}`);
  }
}

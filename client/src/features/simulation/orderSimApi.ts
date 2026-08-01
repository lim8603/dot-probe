import type { SimSnapshot } from './orderSimTypes';

/**
 * order-sim 읽기 표면 (`GET /state`).
 *
 * 기본값은 러너의 기본 바인딩(`ORDER_SIM_HTTP_ADDR=0.0.0.0:51071`)이다.
 * 오늘 목록에 뜨는 시뮬레이터가 하나뿐인 이유도 여기 있다 — 관제의
 * `VITE_FLEET_WS_URL` 과 같은 형태의 **상수 하나**이고, 여러 줄이 뜨려면
 * Solution↔Fleet 라이프사이클(`InitFleet`, MS-003/008)이 먼저 서야 한다.
 */
export const ORDER_SIM_URL: string =
  import.meta.env.VITE_ORDER_SIM_URL ?? 'http://127.0.0.1:51071';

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

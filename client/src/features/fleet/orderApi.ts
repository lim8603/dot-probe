import { FLEET_WS_URL } from './fleetSocket';

/**
 * 콘솔 → Fleet 주문 제출 (TASK-064 ④-d).
 *
 * 주문 제출은 Fleet 의 `POST /orders` 로 간다 — `/ws`·`/rewind` 와 **같은
 * TLS-aware 표면**이라(ADR-041) 스킴이 함께 가고, 인증도 같은 bearer 다
 * (ADR-029 — 브라우저 표면은 client-cert 를 요구하지 않는다). Solution 의
 * `/api/v1` 이 아니라 Fleet 에 직결하는 이유는 주문의 접수·판정(admit)·거부가
 * 전부 Fleet 의 일이고, 그 판정이 이 응답으로 곧장 돌아와야 다이얼로그가
 * 거부를 제자리에서 보여 줄 수 있기 때문이다.
 */

/**
 * WS 주소에서 Fleet REST 주소를 파생한다 — rewind 와 같은 관용구
 * (`ws://host/ws` → `http://host`). 한 env(`VITE_FLEET_WS_URL`)가 ws·rewind·
 * orders 셋의 스킴을 함께 정하므로, `wss` 배포에서는 이 POST 도 자동으로
 * `https` 로 나간다.
 */
export function fleetHttpBase(wsUrl: string = FLEET_WS_URL): string {
  return wsUrl.replace(/^ws(s?):\/\//, 'http$1://').replace(/\/ws$/, '');
}

/** `POST /orders` — SW 업데이트 주문의 요청 본문. */
export interface SwUpdateOrderRequest {
  /** 깔 릴리즈(하나). 화면은 계열→버전 2단으로 고르고 여기엔 release_id 가 온다. */
  releaseId: string;
  /** 대상 로봇의 시리얼(마스터데이터 조인 키). 최소 한 대. */
  robots: string[];
}

/**
 * `POST /orders` 의 전선 본문 — 한 형태에 네 종류가 다 실린다(서버 `SubmitOrderBody`).
 * `kind` 가 서버가 어느 필드를 읽을지 정하므로, 종류마다 필요한 칸만 채워 보낸다.
 * 작업양식(`job_template`)은 고른 양식의 자리(`{…}`)를 `bindings` 로 채워 보내고,
 * Fleet 이 접수 시 그 자리를 치환해 미션으로 펼친다(TASK-060 작업 탭).
 */
export type ConsoleOrderBody =
  | { kind: 'software_update'; release_id: string; robots: string[] }
  | { kind: 'transport'; origin: string; destination: string; payload_type: string }
  | { kind: 'move'; destination: string; robot?: string }
  | { kind: 'job_template'; template_id: string; bindings: Record<string, string> };

/** `POST /orders` 응답 — 서버가 주문을 어떻게 판정했는지. */
export interface SubmitOrderReceipt {
  /** `true` = 주문이 섰다(미션 생성) · `false` = 거부. */
  accepted: boolean;
  /** Probe 발급 주문 id — 수용 시. */
  orderId?: string;
  /** 미션 수(대상 로봇당 하나) — 수용 시. */
  missionCount?: number;
  /** 거부 사유 이름(`UnknownRobot`·`NoServicePoint` 등) — 거부 시. */
  rejection?: string;
}

/** 서버 응답(snake_case)을 클라 형태로. */
interface RawReceipt {
  accepted: boolean;
  order_id?: string;
  mission_count?: number;
  rejection?: string;
}

/**
 * 콘솔 주문을 Fleet 에 제출한다 — 네 탭(운반·이동·작업·SW) 공용 경로.
 *
 * @throws 네트워크 오류나 400/401/5xx 응답에서 `Error`(본문 문구를 싣는다).
 *   200 은 수용·거부 **양쪽 모두** — 거부는 잘못된 요청이 아니라 세계의 판정
 *   (ADR-034)이라 HTTP 오류가 아니고, 응답의 `accepted`/`rejection` 으로 읽는다.
 */
export async function submitOrder(
  body: ConsoleOrderBody,
  token: string,
): Promise<SubmitOrderReceipt> {
  const response = await fetch(`${fleetHttpBase()}/orders`, {
    method: 'POST',
    headers: {
      Authorization: `Bearer ${token}`,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify(body),
  });
  if (!response.ok) {
    const detail = await response.text().catch(() => '');
    throw new Error(detail || `HTTP ${response.status}`);
  }
  const raw = (await response.json()) as RawReceipt;
  return {
    accepted: raw.accepted,
    orderId: raw.order_id,
    missionCount: raw.mission_count,
    rejection: raw.rejection,
  };
}

/** SW 업데이트 주문을 제출한다 — `submitOrder` 로 위임하는 얇은 래퍼(계열→버전 화면의 형태 유지). */
export async function submitSwUpdateOrder(
  body: SwUpdateOrderRequest,
  token: string,
): Promise<SubmitOrderReceipt> {
  return submitOrder(
    { kind: 'software_update', release_id: body.releaseId, robots: body.robots },
    token,
  );
}

import { recoverSession } from '../../api/client';
import type { AppDispatch } from '../../app/store';
import { connectionStatusChanged, fleetUpdateReceived } from './fleetSlice';
import { parseFleetUpdate } from './fleetTypes';

const RECONNECT_DELAY_MS = 2000;

/** WS URL — 환경변수 우선, 기본은 로컬 fleet-serve. */
export const FLEET_WS_URL =
  import.meta.env.VITE_FLEET_WS_URL ?? 'ws://127.0.0.1:8081/ws';

/** 서버가 말하는 서브프로토콜 — 서버는 이것을 선택(에코)해야 한다 (ADR-029). */
export const WS_SUBPROTOCOL = 'probe.fleet.v1';

/**
 * 액세스 토큰을 싣는 서브프로토콜 항목의 접두사.
 *
 * 브라우저 WebSocket 은 커스텀 헤더를 못 싣는다 — 클라가 통제할 수 있는
 * 핸드셰이크 헤더는 `Sec-WebSocket-Protocol` 뿐이다. 그래서 토큰을 두 번째
 * 서브프로토콜로 보낸다: 쿼리스트링과 달리 **URL·액세스 로그·Referer 어디에도
 * 남지 않는다**.
 */
export const BEARER_PREFIX = 'bearer.';

/** 토큰 만료로 서버가 소켓을 닫을 때의 close code (ADR-029). */
export const CLOSE_TOKEN_EXPIRED = 4401;

/**
 * Fleet WS `/ws` 구독 — `FleetUpdate` 를 파싱해 store 에 dispatch 하고,
 * 끊기면 자동 재연결한다. (best-effort fanout, ADR-015 §10)
 *
 * 인증은 핸드셰이크에서 끝나지 않는다: 서버는 토큰의 `exp` 까지만 소켓을
 * 유지하고 {@link CLOSE_TOKEN_EXPIRED} 로 닫는다. 관제 화면은 몇 시간씩 켜
 * 두는 대상이라(액세스 토큰은 15분), 이 코드를 받으면 **재발급 후 재연결**해야
 * 화면이 스스로 복구된다. 그 외의 종료는 서버가 잠깐 사라진 경우이므로 같은
 * 토큰으로 다시 붙는다.
 *
 * @param getToken 현재 액세스 토큰 공급자 — 값이 아니라 함수인 이유는, 재연결
 *   시점에 **그때의** 토큰을 읽어야 하기 때문이다(연결 시점 값을 붙잡으면
 *   재발급 뒤에도 낡은 토큰으로 재시도한다).
 * @returns cleanup 함수 — 호출 시 재연결 중단 + 소켓 종료.
 */
export function connectFleetSocket(
  dispatch: AppDispatch,
  url: string,
  getToken: () => string | null,
): () => void {
  let socket: WebSocket | null = null;
  let reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  let closed = false;

  const retryLater = () => {
    if (closed) return;
    reconnectTimer = setTimeout(() => open(getToken()), RECONNECT_DELAY_MS);
  };

  const open = (token: string | null) => {
    if (closed) return;
    // 자격증명 없이는 열지 않는다 — 서버가 401 로 거절하므로 시도해 봐야
    // 재연결 루프만 돈다.
    if (!token) {
      dispatch(connectionStatusChanged('disconnected'));
      retryLater();
      return;
    }

    dispatch(connectionStatusChanged('connecting'));
    socket = new WebSocket(url, [WS_SUBPROTOCOL, `${BEARER_PREFIX}${token}`]);

    socket.onopen = () => dispatch(connectionStatusChanged('connected'));

    socket.onmessage = (event) => {
      try {
        // 런타임 가드 파싱(ADR-025) — 형태가 어긋난 프레임은 조용히 버린다.
        const update = parseFleetUpdate(JSON.parse(event.data as string));
        if (update) dispatch(fleetUpdateReceived(update));
      } catch {
        // malformed frame — 무시 (best-effort)
      }
    };

    socket.onclose = (event) => {
      dispatch(connectionStatusChanged('disconnected'));
      if (closed) return;
      if (event.code === CLOSE_TOKEN_EXPIRED) {
        // 세션 복구는 REST 401 과 같은 단일 비행을 공유한다(토큰 회전 경합).
        void recoverSession().then((fresh) => {
          if (closed) return;
          if (fresh) open(fresh);
          else retryLater();
        });
        return;
      }
      retryLater();
    };

    // 에러 시 close 를 유발해 재연결 경로로 합류.
    socket.onerror = () => socket?.close();
  };

  open(getToken());

  return () => {
    closed = true;
    if (reconnectTimer) clearTimeout(reconnectTimer);
    socket?.close();
  };
}

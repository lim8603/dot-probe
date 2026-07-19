import type { AppDispatch } from '../../app/store';
import { connectionStatusChanged, fleetUpdateReceived } from './fleetSlice';
import { parseFleetUpdate } from './fleetTypes';

const RECONNECT_DELAY_MS = 2000;

/** WS URL — 환경변수 우선, 기본은 로컬 fleet-serve. */
export const FLEET_WS_URL =
  import.meta.env.VITE_FLEET_WS_URL ?? 'ws://127.0.0.1:8081/ws';

/**
 * Fleet WS `/ws` 구독 — `FleetUpdate` 를 파싱해 store 에 dispatch 하고,
 * 끊기면 자동 재연결한다. (best-effort fanout, ADR-015 §10)
 *
 * @returns cleanup 함수 — 호출 시 재연결 중단 + 소켓 종료.
 */
export function connectFleetSocket(dispatch: AppDispatch, url: string): () => void {
  let socket: WebSocket | null = null;
  let reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  let closed = false;

  const open = () => {
    dispatch(connectionStatusChanged('connecting'));
    socket = new WebSocket(url);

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

    socket.onclose = () => {
      dispatch(connectionStatusChanged('disconnected'));
      if (!closed) {
        reconnectTimer = setTimeout(open, RECONNECT_DELAY_MS);
      }
    };

    // 에러 시 close 를 유발해 재연결 경로로 합류.
    socket.onerror = () => socket?.close();
  };

  open();

  return () => {
    closed = true;
    if (reconnectTimer) clearTimeout(reconnectTimer);
    socket?.close();
  };
}

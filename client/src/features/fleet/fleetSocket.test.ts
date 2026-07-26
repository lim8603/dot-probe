import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  BEARER_PREFIX,
  CLOSE_TOKEN_EXPIRED,
  WS_SUBPROTOCOL,
  connectFleetSocket,
} from './fleetSocket';

/**
 * Fleet WS 인증 배선 (#112, ADR-029).
 *
 * E2E 는 `page.routeWebSocket` 으로 `/ws` 를 가로채므로 브라우저 테스트가
 * 이 핸드셰이크에 **도달하지 않는다** — 서버 쪽은 `servers/fleet/tests/ws_auth.rs`
 * 가, 클라 쪽은 이 파일이 지킨다.
 */

const recoverSession = vi.hoisted(() => vi.fn<() => Promise<string | null>>());
vi.mock('../../api/client', () => ({ recoverSession }));

const URL = 'ws://fleet.test/ws';

/** 생성된 소켓을 붙잡아 두는 테스트 더블. */
class FakeSocket {
  static instances: FakeSocket[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: ((event: { code: number }) => void) | null = null;
  onerror: (() => void) | null = null;
  closed = false;

  readonly url: string;
  readonly protocols?: string[];

  constructor(url: string, protocols?: string[]) {
    this.url = url;
    this.protocols = protocols;
    FakeSocket.instances.push(this);
  }

  close(): void {
    this.closed = true;
  }
}

const dispatch = vi.fn();

beforeEach(() => {
  FakeSocket.instances = [];
  dispatch.mockClear();
  recoverSession.mockReset();
  vi.stubGlobal('WebSocket', FakeSocket);
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

function latest(): FakeSocket {
  const socket = FakeSocket.instances.at(-1);
  expect(socket).toBeDefined();
  return socket as FakeSocket;
}

describe('connectFleetSocket', () => {
  it('토큰을 서브프로토콜로 실어 보낸다 (URL 에는 남기지 않는다)', () => {
    const cleanup = connectFleetSocket(dispatch, URL, () => 'tok-1');

    const socket = latest();
    expect(socket.url).toBe(URL);
    expect(socket.protocols).toEqual([WS_SUBPROTOCOL, `${BEARER_PREFIX}tok-1`]);
    // 쿼리스트링으로 새지 않았는지 — 액세스 로그에 남는 경로다.
    expect(socket.url).not.toContain('tok-1');
    cleanup();
  });

  it('토큰이 없으면 소켓을 열지 않고, 생긴 뒤에 붙는다', () => {
    let token: string | null = null;
    const cleanup = connectFleetSocket(dispatch, URL, () => token);

    expect(FakeSocket.instances).toHaveLength(0);

    token = 'tok-late';
    vi.advanceTimersByTime(2000);
    expect(latest().protocols).toEqual([WS_SUBPROTOCOL, `${BEARER_PREFIX}tok-late`]);
    cleanup();
  });

  it('4401 종료는 재발급 후 **새 토큰**으로 재연결한다', async () => {
    recoverSession.mockResolvedValue('tok-2');
    const cleanup = connectFleetSocket(dispatch, URL, () => 'tok-1');

    latest().onclose?.({ code: CLOSE_TOKEN_EXPIRED });
    await vi.waitFor(() => expect(FakeSocket.instances).toHaveLength(2));

    expect(recoverSession).toHaveBeenCalledTimes(1);
    expect(latest().protocols).toEqual([WS_SUBPROTOCOL, `${BEARER_PREFIX}tok-2`]);
    cleanup();
  });

  it('보통의 종료는 재발급 없이 같은 토큰으로 다시 붙는다', () => {
    const cleanup = connectFleetSocket(dispatch, URL, () => 'tok-1');

    // 1006 = 비정상 종료(서버가 잠깐 사라짐). 자격증명 문제가 아니다.
    latest().onclose?.({ code: 1006 });
    vi.advanceTimersByTime(2000);

    expect(recoverSession).not.toHaveBeenCalled();
    expect(FakeSocket.instances).toHaveLength(2);
    expect(latest().protocols).toEqual([WS_SUBPROTOCOL, `${BEARER_PREFIX}tok-1`]);
    cleanup();
  });

  it('cleanup 뒤에는 재발급도 재연결도 하지 않는다', async () => {
    recoverSession.mockResolvedValue('tok-2');
    const cleanup = connectFleetSocket(dispatch, URL, () => 'tok-1');
    const socket = latest();

    cleanup();
    socket.onclose?.({ code: CLOSE_TOKEN_EXPIRED });
    await vi.advanceTimersByTimeAsync(5000);

    expect(FakeSocket.instances).toHaveLength(1);
  });

  it('재발급이 실패하면 재연결만 재시도한다 (세션 종료는 client 가 처리)', async () => {
    recoverSession.mockResolvedValue(null);
    const cleanup = connectFleetSocket(dispatch, URL, () => 'tok-1');

    latest().onclose?.({ code: CLOSE_TOKEN_EXPIRED });
    await vi.waitFor(() => expect(recoverSession).toHaveBeenCalled());
    await vi.advanceTimersByTimeAsync(2000);

    expect(FakeSocket.instances).toHaveLength(2);
    cleanup();
  });
});

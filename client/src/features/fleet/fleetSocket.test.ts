import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  BEARER_PREFIX,
  CLOSE_TOKEN_EXPIRED,
  WS_SUBPROTOCOL,
  connectFleetSocket,
} from './fleetSocket';

/**
 * Fleet WS authentication wiring. See ADR-029.
 *
 * E2E intercepts `/ws` with `page.routeWebSocket`, so browser tests never reach this handshake.
 * `servers/fleet/tests/ws_auth.rs` covers the server side; this file covers the client side.
 */

const recoverSession = vi.hoisted(() => vi.fn<() => Promise<string | null>>());
vi.mock('../../api/client', () => ({ recoverSession }));

const URL = 'ws://fleet.test/ws';

/** Test double that records every socket created. */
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
  it('sends the token as a subprotocol, never in the URL', () => {
    const cleanup = connectFleetSocket(dispatch, URL, () => 'tok-1');

    const socket = latest();
    expect(socket.url).toBe(URL);
    expect(socket.protocols).toEqual([WS_SUBPROTOCOL, `${BEARER_PREFIX}tok-1`]);
    // A query string would leak it into access logs.
    expect(socket.url).not.toContain('tok-1');
    cleanup();
  });

  it('opens no socket without a token and connects once one exists', () => {
    let token: string | null = null;
    const cleanup = connectFleetSocket(dispatch, URL, () => token);

    expect(FakeSocket.instances).toHaveLength(0);

    token = 'tok-late';
    vi.advanceTimersByTime(2000);
    expect(latest().protocols).toEqual([WS_SUBPROTOCOL, `${BEARER_PREFIX}tok-late`]);
    cleanup();
  });

  it('reconnects with a fresh token after a 4401 close', async () => {
    recoverSession.mockResolvedValue('tok-2');
    const cleanup = connectFleetSocket(dispatch, URL, () => 'tok-1');

    latest().onclose?.({ code: CLOSE_TOKEN_EXPIRED });
    await vi.waitFor(() => expect(FakeSocket.instances).toHaveLength(2));

    expect(recoverSession).toHaveBeenCalledTimes(1);
    expect(latest().protocols).toEqual([WS_SUBPROTOCOL, `${BEARER_PREFIX}tok-2`]);
    cleanup();
  });

  it('reconnects with the same token after an ordinary close', () => {
    const cleanup = connectFleetSocket(dispatch, URL, () => 'tok-1');

    // 1006 = abnormal closure (server briefly gone), not a credential problem.
    latest().onclose?.({ code: 1006 });
    vi.advanceTimersByTime(2000);

    expect(recoverSession).not.toHaveBeenCalled();
    expect(FakeSocket.instances).toHaveLength(2);
    expect(latest().protocols).toEqual([WS_SUBPROTOCOL, `${BEARER_PREFIX}tok-1`]);
    cleanup();
  });

  it('neither refreshes nor reconnects after cleanup', async () => {
    recoverSession.mockResolvedValue('tok-2');
    const cleanup = connectFleetSocket(dispatch, URL, () => 'tok-1');
    const socket = latest();

    cleanup();
    socket.onclose?.({ code: CLOSE_TOKEN_EXPIRED });
    await vi.advanceTimersByTimeAsync(5000);

    expect(FakeSocket.instances).toHaveLength(1);
  });

  /**
   * A failed refresh ends the session in the API client, which clears the token; the socket
   * then waits without credentials instead of reconnecting with the expired one, and comes back
   * once a login puts a token in place again.
   */
  it('does not reconnect after a failed refresh until a token exists again', async () => {
    let token: string | null = 'tok-1';
    recoverSession.mockImplementation(async () => {
      token = null;
      return null;
    });
    const cleanup = connectFleetSocket(dispatch, URL, () => token);

    latest().onclose?.({ code: CLOSE_TOKEN_EXPIRED });
    await vi.waitFor(() => expect(recoverSession).toHaveBeenCalled());
    await vi.advanceTimersByTimeAsync(2000);
    expect(FakeSocket.instances).toHaveLength(1);

    token = 'tok-3';
    await vi.advanceTimersByTimeAsync(2000);
    expect(FakeSocket.instances).toHaveLength(2);
    expect(latest().protocols).toEqual([WS_SUBPROTOCOL, `${BEARER_PREFIX}tok-3`]);
    cleanup();
  });
});

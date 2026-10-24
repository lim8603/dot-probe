import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  BEARER_PREFIX,
  CLOSE_TOKEN_EXPIRED,
  WS_SUBPROTOCOL,
  activeFleetWsUrl,
  connectFleetSocket,
  parseFleetWsUrls,
} from './fleetSocket';
import { fleetReached } from './fleetSlice';

/**
 * Fleet WS authentication wiring. See ADR-029.
 *
 * E2E intercepts `/ws` with `page.routeWebSocket`, so browser tests never reach this handshake.
 * `servers/fleet/tests/ws_auth.rs` covers the server side; this file covers the client side.
 */

const recoverFleetSession = vi.hoisted(() => vi.fn<() => Promise<string | null>>());
vi.mock('../../api/client', () => ({ recoverFleetSession }));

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
  recoverFleetSession.mockReset();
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
    recoverFleetSession.mockResolvedValue('tok-2');
    const cleanup = connectFleetSocket(dispatch, URL, () => 'tok-1');

    latest().onclose?.({ code: CLOSE_TOKEN_EXPIRED });
    await vi.waitFor(() => expect(FakeSocket.instances).toHaveLength(2));

    expect(recoverFleetSession).toHaveBeenCalledTimes(1);
    expect(latest().protocols).toEqual([WS_SUBPROTOCOL, `${BEARER_PREFIX}tok-2`]);
    cleanup();
  });

  it('reconnects with the same token after an ordinary close', () => {
    const cleanup = connectFleetSocket(dispatch, URL, () => 'tok-1');

    // 1006 = abnormal closure (server briefly gone), not a credential problem.
    latest().onclose?.({ code: 1006 });
    vi.advanceTimersByTime(2000);

    expect(recoverFleetSession).not.toHaveBeenCalled();
    expect(FakeSocket.instances).toHaveLength(2);
    expect(latest().protocols).toEqual([WS_SUBPROTOCOL, `${BEARER_PREFIX}tok-1`]);
    cleanup();
  });

  it('neither refreshes nor reconnects after cleanup', async () => {
    recoverFleetSession.mockResolvedValue('tok-2');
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
    recoverFleetSession.mockImplementation(async () => {
      token = null;
      return null;
    });
    const cleanup = connectFleetSocket(dispatch, URL, () => token);

    latest().onclose?.({ code: CLOSE_TOKEN_EXPIRED });
    await vi.waitFor(() => expect(recoverFleetSession).toHaveBeenCalled());
    await vi.advanceTimersByTimeAsync(2000);
    expect(FakeSocket.instances).toHaveLength(1);

    token = 'tok-3';
    await vi.advanceTimersByTimeAsync(2000);
    expect(FakeSocket.instances).toHaveLength(2);
    expect(latest().protocols).toEqual([WS_SUBPROTOCOL, `${BEARER_PREFIX}tok-3`]);
    cleanup();
  });

  /** A redundant pair: only the active fleet serves `/ws`. */
  it('moves to the other fleet when a socket closes without opening, and stays on one that opened', () => {
    const pair = ['ws://fleet-a.test/ws', 'ws://fleet-b.test/ws'];
    const cleanup = connectFleetSocket(dispatch, pair, () => 'tok-1');
    expect(latest().url).toBe(pair[0]);

    // A refuses: the standby does not serve /ws.
    latest().onclose?.({ code: 1006 });
    vi.advanceTimersByTime(2000);
    expect(latest().url).toBe(pair[1]);

    latest().onopen?.();
    expect(dispatch).toHaveBeenCalledWith(fleetReached(pair[1]));
    expect(activeFleetWsUrl()).toBe(pair[1]);

    // B drops after serving (a restart, say): the next attempt tries B first.
    latest().onclose?.({ code: 1006 });
    vi.advanceTimersByTime(2000);
    expect(latest().url).toBe(pair[1]);
    cleanup();
  });
});

describe('connectFleetSocket on a floor switch', () => {
  it('points REST calls at the new floor at once and ignores the old socket from then on', () => {
    const floorA = 'ws://floor-a.test/ws';
    const floorB = 'ws://floor-b.test/ws';
    const cleanupA = connectFleetSocket(dispatch, [floorA], () => 'tok-1');
    const socketA = latest();
    cleanupA();

    const cleanupB = connectFleetSocket(dispatch, [floorB], () => 'tok-1');
    expect(activeFleetWsUrl()).toBe(floorB);
    dispatch.mockClear();

    // The old socket's handshake lands late, then it closes and a stray frame arrives.
    socketA.onopen?.();
    socketA.onclose?.({ code: 1006 });
    socketA.onmessage?.({ data: JSON.stringify({ sim_time_ms: 1, robots: [] }) });
    vi.advanceTimersByTime(5000);

    expect(activeFleetWsUrl()).toBe(floorB);
    expect(dispatch).not.toHaveBeenCalled();
    expect(FakeSocket.instances.filter((s) => s.url === floorA)).toHaveLength(1);
    cleanupB();
  });

  it('falls back to the console fleet address for an empty list', () => {
    const cleanup = connectFleetSocket(dispatch, [], () => 'tok-1');
    expect(latest().url).toBe(activeFleetWsUrl());
    cleanup();
  });
});

describe('parseFleetWsUrls', () => {
  it('reads one URL or a pair, and falls back to a local fleet', () => {
    expect(parseFleetWsUrls('ws://a/ws')).toEqual(['ws://a/ws']);
    expect(parseFleetWsUrls(' ws://a/ws , ,ws://b/ws ')).toEqual(['ws://a/ws', 'ws://b/ws']);
    expect(parseFleetWsUrls(undefined)).toEqual(['ws://127.0.0.1:8081/ws']);
    expect(parseFleetWsUrls('')).toEqual(['ws://127.0.0.1:8081/ws']);
  });
});

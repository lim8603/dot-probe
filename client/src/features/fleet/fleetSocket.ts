import { recoverFleetSession } from '../../api/client';
import type { AppDispatch } from '../../app/store';
import { perfEnabled, recordWsFrame } from '../perf/framePerf';
import { connectionStatusChanged, fleetReached, fleetUpdateReceived } from './fleetSlice';
import { parseFleetUpdate } from './fleetTypes';
import { fleetHttpBase } from './orderApi';

const RECONNECT_DELAY_MS = 2000;

/**
 * Wait between attempts once the fleet has refused a token fresh from a refresh. A refused console
 * stays refused until someone fixes the keys, so it asks seldom instead of every two seconds.
 */
export const REFUSED_RETRY_MS = 30_000;

/**
 * Reads the Fleet WS URLs: one, or a redundant pair's two separated by commas (only the active fleet
 * serves `/ws`, so whichever answers is the fleet). Blank means a local fleet-serve.
 */
export function parseFleetWsUrls(raw: string | undefined): string[] {
  const urls = (raw ?? '')
    .split(',')
    .map((url) => url.trim())
    .filter((url) => url.length > 0);
  return urls.length > 0 ? urls : ['ws://127.0.0.1:8081/ws'];
}

/** Fleet WS URLs from the env var. */
export const FLEET_WS_URLS: readonly string[] = parseFleetWsUrls(import.meta.env.VITE_FLEET_WS_URL);

let activeUrl = FLEET_WS_URLS[0];

/**
 * The fleet REST, rewind and history calls go to: the URL the current socket opened, else the first
 * candidate of the current connection. A closed connection never writes it, so a late `onopen` of the
 * previous floor's socket cannot point calls back at that floor's fleet.
 */
export function activeFleetWsUrl(): string {
  return activeUrl;
}

/** Subprotocol the server must select (echo) in the handshake. See ADR-029. */
export const WS_SUBPROTOCOL = 'probe.fleet.v1';

/**
 * Prefix of the subprotocol entry that carries the access token.
 *
 * Browser WebSockets cannot send custom headers; `Sec-WebSocket-Protocol` is the only handshake
 * header the client controls. The token therefore goes as a second subprotocol, which unlike a
 * query string never lands in URLs, access logs or Referer headers.
 */
export const BEARER_PREFIX = 'bearer.';

/** Close code the server uses when the token expires. See ADR-029. */
export const CLOSE_TOKEN_EXPIRED = 4401;

/**
 * Subscribes to Fleet's WS `/ws`: parses each `FleetUpdate`, dispatches it to the store, and
 * reconnects when the socket drops (best-effort fanout, ADR-015). With two URLs, a socket that
 * closes without ever opening moves the next attempt to the other one. Connecting points the REST
 * calls at the first candidate at once; an empty list means the console's own fleet address (VITE_FLEET_WS_URL).
 *
 * Authentication does not end at the handshake: the server keeps the socket only until the
 * token's `exp` and then closes it with {@link CLOSE_TOKEN_EXPIRED}. Monitoring screens stay open
 * for hours while access tokens last 15 minutes, so on that code the client refreshes the token
 * and reconnects. Any other close of a socket that had opened means the server went away briefly,
 * and the same token is reused.
 *
 * A token the fleet refuses at the handshake reaches the browser only as a close without a code
 * (1006), the same as a fleet that is not there. So a socket that closes without opening asks the
 * fleet's `/status` with the same token: a 401 there means the token is refused. The first refusal
 * refreshes the token and reconnects at once; a fresh token refused again means the fleet does not
 * trust this console (another signing key), which no refresh mends, so the status becomes
 * `refused` and attempts slow to {@link REFUSED_RETRY_MS} without refreshing again until the token
 * changes by other means.
 *
 * @param getToken - Supplies the current access token. A function rather than a value so each
 *   reconnect reads the token of that moment; a captured value would retry with a stale token
 *   after a refresh.
 * @returns Cleanup that stops reconnecting and closes the socket.
 */
export function connectFleetSocket(
  dispatch: AppDispatch,
  urls: string | readonly string[],
  getToken: () => string | null,
): () => void {
  const given = typeof urls === 'string' ? [urls] : urls;
  const candidates = given.length > 0 ? given : FLEET_WS_URLS;
  activeUrl = candidates[0];
  let next = 0;
  let socket: WebSocket | null = null;
  let reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  let closed = false;
  // The token a refusal was last refreshed into; refused again, it is not refreshed a second time.
  let refreshedOnRefusal: string | null = null;
  // Once refused, the status says so through the slow attempts after it, rather than blinking
  // through connecting and disconnected each time; an open socket or a fleet plainly not there ends it.
  let refusedNow = false;
  const report = (status: 'connecting' | 'disconnected') => {
    if (!refusedNow) dispatch(connectionStatusChanged(status));
  };

  const retryLater = (delayMs = RECONNECT_DELAY_MS) => {
    if (closed) return;
    reconnectTimer = setTimeout(() => open(getToken()), delayMs);
  };

  const refreshAndOpen = () => {
    // Shares the single-flight session recovery with REST 401s to avoid token rotation races.
    return recoverFleetSession().then((fresh) => {
      if (closed) return;
      if (fresh) open(fresh);
      else retryLater();
      return fresh;
    });
  };

  // A socket that never opened: a fleet that is not there, or one that refused the token.
  const checkRefusal = async (url: string, token: string) => {
    let refused = false;
    try {
      const response = await fetch(`${fleetHttpBase(url)}/status`, {
        headers: { Authorization: `Bearer ${token}` },
      });
      refused = response.status === 401;
    } catch {
      // Unreachable: not a refusal.
    }
    if (closed) return;
    if (!refused) {
      refusedNow = false;
      report('disconnected');
      retryLater();
      return;
    }
    if (token === refreshedOnRefusal) {
      refusedNow = true;
      dispatch(connectionStatusChanged('refused'));
      retryLater(REFUSED_RETRY_MS);
      return;
    }
    refreshedOnRefusal = (await refreshAndOpen()) ?? null;
  };

  const open = (token: string | null) => {
    if (closed) return;
    // Never open without credentials: the server answers 401 and the attempt only spins the
    // reconnect loop.
    if (!token) {
      report('disconnected');
      retryLater();
      return;
    }

    report('connecting');
    const url = candidates[next];
    let opened = false;
    socket = new WebSocket(url, [WS_SUBPROTOCOL, `${BEARER_PREFIX}${token}`]);

    socket.onopen = () => {
      if (closed) return;
      opened = true;
      refreshedOnRefusal = null;
      refusedNow = false;
      activeUrl = url;
      dispatch(fleetReached(url));
      dispatch(connectionStatusChanged('connected'));
    };

    socket.onmessage = (event) => {
      if (closed) return;
      const started = perfEnabled ? performance.now() : 0;
      try {
        // Runtime-guarded parse (ADR-025); malformed frames are dropped silently.
        const update = parseFleetUpdate(JSON.parse(event.data as string));
        if (!update) return;
        const parsed = perfEnabled ? performance.now() : 0;
        dispatch(fleetUpdateReceived(update));
        if (perfEnabled) {
          recordWsFrame((event.data as string).length, started, parsed, update.robots.length);
        }
      } catch {
        // Invalid JSON: ignored (best-effort).
      }
    };

    socket.onclose = (event) => {
      // After cleanup the next connection owns the status; this late close must not overwrite it.
      if (closed) return;
      report('disconnected');
      if (event.code === CLOSE_TOKEN_EXPIRED) {
        void refreshAndOpen();
        return;
      }
      if (!opened) {
        next = (next + 1) % candidates.length;
        void checkRefusal(url, token);
        return;
      }
      retryLater();
    };

    // An error forces a close so recovery goes through the reconnect path.
    socket.onerror = () => socket?.close();
  };

  open(getToken());

  return () => {
    closed = true;
    if (reconnectTimer) clearTimeout(reconnectTimer);
    socket?.close();
    dispatch(connectionStatusChanged('disconnected'));
  };
}

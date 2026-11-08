import { recoverFleetSession } from '../../api/client';
import type { AppDispatch } from '../../app/store';
import { perfEnabled, recordWsFrame } from '../perf/framePerf';
import { connectionStatusChanged, fleetReached, fleetUpdateReceived } from './fleetSlice';
import { parseFleetUpdate } from './fleetTypes';

const RECONNECT_DELAY_MS = 2000;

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
 * and reconnects. Any other close means the server went away briefly, and the same token is
 * reused.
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

  const retryLater = () => {
    if (closed) return;
    reconnectTimer = setTimeout(() => open(getToken()), RECONNECT_DELAY_MS);
  };

  const open = (token: string | null) => {
    if (closed) return;
    // Never open without credentials: the server answers 401 and the attempt only spins the
    // reconnect loop.
    if (!token) {
      dispatch(connectionStatusChanged('disconnected'));
      retryLater();
      return;
    }

    dispatch(connectionStatusChanged('connecting'));
    const url = candidates[next];
    let opened = false;
    socket = new WebSocket(url, [WS_SUBPROTOCOL, `${BEARER_PREFIX}${token}`]);

    socket.onopen = () => {
      if (closed) return;
      opened = true;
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
      dispatch(connectionStatusChanged('disconnected'));
      if (!opened) next = (next + 1) % candidates.length;
      if (event.code === CLOSE_TOKEN_EXPIRED) {
        // Shares the single-flight session recovery with REST 401s to avoid token rotation races.
        void recoverFleetSession().then((fresh) => {
          if (closed) return;
          if (fresh) open(fresh);
          else retryLater();
        });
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

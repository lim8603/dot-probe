import { useEffect, useState } from 'react';
import { useAppSelector } from '../../app/hooks';
import type { ConnectionStatus } from './fleetTypes';

/**
 * How long an open socket may go without a frame before the fleet is shown as not answering, ms.
 *
 * A serving fleet sends a frame every tick (about 200 ms) whether anything moved or not, and its
 * clock is never paused while it serves, so a gap of seconds means its loop has stopped or stalled
 * while the process still holds the socket. The threshold leaves room for slow ticks on a large
 * floor.
 */
export const FLEET_SILENCE_MS = 5_000;

/**
 * How long the fleet has been quiet on an open socket, ms, once that reaches
 * {@link FLEET_SILENCE_MS}; `null` while frames keep coming or when the socket is not open (the
 * connection line says that case).
 *
 * @param heardAtMono - `performance.now()` of the last frame, or of the socket opening.
 * @param nowMono - `performance.now()` at the check.
 */
export function fleetSilentForMs(status: ConnectionStatus, heardAtMono: number | null, nowMono: number): number | null {
  if (status !== 'connected' || heardAtMono === null) return null;
  const gap = nowMono - heardAtMono;
  return gap >= FLEET_SILENCE_MS ? gap : null;
}

/** Interval of the silence check while the socket is open, ms; the shown count is in seconds. */
const CHECK_MS = 1_000;

/**
 * The fleet's silence on the open socket as {@link fleetSilentForMs} judges it, checked every
 * second: no frame arrives to re-render the screen while the fleet is quiet.
 */
export function useFleetSilence(): number | null {
  const status = useAppSelector((s) => s.fleet.connectionStatus);
  const heardAtMono = useAppSelector((s) => s.fleet.heardAtMono);
  const [now, setNow] = useState(() => performance.now());
  useEffect(() => {
    if (status !== 'connected') return undefined;
    const timer = setInterval(() => setNow(performance.now()), CHECK_MS);
    return () => clearInterval(timer);
  }, [status]);
  return fleetSilentForMs(status, heardAtMono, now);
}
